--!strict

local S = require("./shared")
local anims = S.anims
local attachment = S.attachment
local bullet = S.bullet
local collision = S.collision
local dimming_chips = S.dimming_chips
local hitbox = S.hitbox
local looks = S.looks
local navi_helpers = S.navi_helpers
local panels = S.panels
local regions = S.regions
local sparks = S.sparks
local swords = S.swords
local zeta = S.zeta
local STEP_REQUIRE = S.STEP_REQUIRE
local STEP_FORBID = S.STEP_FORBID
local SPR = S.SPR
local FX = S.FX
local SFX = S.SFX
local dim_hitbox = S.dim_hitbox
local dim_spawn = S.dim_spawn
local random_enemy_free_panel = S.random_enemy_free_panel

-- =============================================================================
-- 1..5. All 12 Zeta PAs (0x140..0x14B): 300-tick free-move true Invis (`0x91`)
--       + unlimited real underlying chip re-fire on A-press via `lib/zeta.luau`!
-- =============================================================================
local function make_zeta_action(id: string, chip: Chip?, canon_tier: number): Action
    return new.action {
        id = id,
        update = function(me: Object)
            zeta.activate(me, chip, canon_tier)
        end,
    }
end

-- =============================================================================
-- 6. TimeBom+ (`timebom`, 0x14C): AttackObj 0x29 (`param=1`, 0x080DADF8..0x080DB050).
--    200-HP neutral destructible obstacle (`0c-39` `shadow = "ground"`, unflipped) on random
--    solid unoccupied enemy panel; 16t `anim 0` appear -> 210t `anim 1` countdown (`60+60+60+30`,
--    `hidden_parts` `0x38000000 -> 0x34000000 -> 0x2C000000 -> 0x1C000000`, SFX 0x8A x3 + 0x8B);
--    blasts ALL panels of whichever side's area TimeBom+ currently stands on (`0x080DAFD2..0x080DB040`,
--    SFX `0xED`, `shake_camera(1, 60)`).
-- =============================================================================
type TimeBomPlusState = { sub: number, ticks: number }

local function timebom_plus_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    if me.hp == 0 then
        battle.play_sound(SFX.blast)
        battle.effect(me.pos, FX.blast)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local TIMEBOM_PLUS_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if me.sprite.steps < 16 then
            return
        end
        if not field.check(me.panel_x, me.panel_y, panels.SOLID, panels.OCCUPIED) then
            me:set_action(2)
            return
        end
        local s = me.state :: TimeBomPlusState
        s.sub = 0
        s.ticks = 60
        me.anim, me.anim_loaded = 1, 0xFF
        me.sprite.hidden_parts = 0x38000000
        battle.play_sound(SFX.timebomb_tick)
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = timebom_plus_destroy,
    [5] = obstacle.knocked_back,
    [6] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        local s = me.state :: TimeBomPlusState
        s.ticks -= 1
        if s.ticks > 0 then
            return
        end
        if s.sub == 0 then
            s.sub = 4
            s.ticks = 60
            me.sprite.hidden_parts = 0x34000000
            battle.play_sound(SFX.timebomb_tick)
        elseif s.sub == 4 then
            s.sub = 8
            s.ticks = 60
            me.sprite.hidden_parts = 0x2C000000
            battle.play_sound(SFX.timebomb_tick)
        elseif s.sub == 8 then
            s.sub = 12
            s.ticks = 30
            me.sprite.hidden_parts = 0x1C000000
            battle.play_sound(SFX.timebomb_last)
        else
            -- ROM 0x080DAFD2..0x080DB040: blast whichever side's area TimeBom+ currently stands on!
            local cur_panel = field.panel(me.panel_x, me.panel_y)
            local target_side = if cur_panel then cur_panel.alliance else bit32.bxor(me.alliance, 1)
            local attacker_side = bit32.bxor(target_side, 1)
            me.alliance, me.flip = attacker_side, 0
            local area = regions.other_area[attacker_side]
            hitbox.spawn(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 0,
                z = 0,
                region = area,
                hit_effect = sparks.blast,
                target = collision.hits_navis,
                self_type = collision.attack,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 3,
            })
            battle.region_effects(me.panel_x, me.panel_y, area, attacker_side, FX.blast, 0)
            battle.play_sound(SFX.bonus)
            battle.shake_camera(1, 60)
            me.hp = 1
            me:set_action(2)
        end
    end,
}
-- Support both `own_from_6` (index 6) and raw index 8 lookup via `obstacle.action_byte(me, 8)`.
TIMEBOM_PLUS_ACTIONS[8] = TIMEBOM_PLUS_ACTIONS[6]

local TIMEBOM_OBJ = new.kind {
    id = "pa/timebom-plus-bomb",
    pool = "attack",
    state = { sub = "u8", ticks = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.timebom_plus)
            sp.shadow = "ground"
            -- ROM 0x080DAE46: `0c-39` is never flipped so countdown digits read forwards on both sides.
            sp:set_flip(0)
            looks.by_console(sp, "hflip", false, true)
            me.anim, me.anim_loaded = 0, 0
            sp:set_animation(0)
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 200, 200 -- ROM 0x080F9BEC[1] = 200 HP!
            me.timer = 6000
            local s = me.state :: TimeBomPlusState
            s.sub = 0
            s.ticks = 60
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me)
            me:hit_spark()
            if not battle.time_up() then
                local a = obstacle.react(me, "breaks")
                if a then
                    local fn = TIMEBOM_PLUS_ACTIONS[a]
                    if fn then
                        fn(me)
                    end
                end
            end
            me:update_sprite()
            if me.has_collision then
                me.collision:present()
            end
        else
            me:destroy()
        end
    end,
}

local TIMEBOM_CTRL = new.kind {
    id = "pa/timebom-plus-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "TimeBom+",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local rx, ry = random_enemy_free_panel(me.alliance)
                if rx and ry then
                    local o = battle.spawn(TIMEBOM_OBJ)
                    if o then
                        o.panel_x, o.panel_y = rx, ry
                        o.alliance, o.flip = me.alliance, me.flip
                        o:set_damage_word(dimming_chips.damage_plus(me, 0))
                        o.run_while_dimmed = true
                        obstacle.register(o, me.alliance, 1)
                    end
                else
                    battle.effect(me.pos, FX.puff)
                end
                me.timer = 18
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t < 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

-- =============================================================================
-- 7. H-Burst (0x14D, 0x080B24B0 -> AttackObj 0x14 0x080D7E92..0x080D7FE8):
--    Non-dimming probing row shot (1 panel/t, `collision.nothing`, SFX `0x7D`, muzzle `0c-1c`) ->
--    on touching a target, triggers 5 alternating `regions.x`/`regions.plus` blasts
--    (8t apart, `hit_mod=0`, `14-0d` anim 1 puff, no extra SFX)!
-- =============================================================================
type HBurstShotState = { stage: number, blasts: number, tick: number }

local HBURST_SHOT_KIND = new.kind {
    id = "pa/h-burst-shot",
    pool = "attack",
    state = { stage = "u8", blasts = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = false
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            local s = me.state :: HBurstShotState
            s.stage = 0
            s.blasts = 0
            s.tick = 0
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.nothing, collision.hits_navis, 0)
            me.collision:set_hit_effect(nil)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: HBurstShotState
            if s.stage == 0 then
                if c.hit_flags ~= 0 then
                    c:set_region(nil)
                    s.stage = 1
                    s.blasts = 1
                    s.tick = 8
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0x10_0000,
                        region = regions.x,
                        hit_effect = sparks.blast,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 0,
                    })
                    battle.region_effects(me.panel_x, me.panel_y, regions.x, me.alliance, FX.hburst_puff, 0x10_0000)
                    c:present()
                    return
                end
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) then
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
                c.panel_x, c.panel_y = nx, me.panel_y
                c:present()
            else
                s.tick -= 1
                if s.tick == 0 then
                    s.blasts += 1
                    local reg = if s.blasts % 2 == 1 then regions.x else regions.plus
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0x10_0000,
                        region = reg,
                        hit_effect = sparks.blast,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 0,
                    })
                    battle.region_effects(me.panel_x, me.panel_y, reg, me.alliance, FX.hburst_puff, 0x10_0000)
                    if s.blasts >= 5 then
                        c:set_region(nil)
                        me:set_lifecycle("destroy")
                        return
                    end
                    s.tick = 8
                end
                c:present()
            end
        else
            me:destroy()
        end
    end,
}

type PaActState = { timer: number, hits: number }

local HBURST_ACTION = new.action {
    id = "pa/h-burst-action",
    state = { timer = "u16", hits = "u8" },
    update = function(me: Object, s: PaActState)
        if me.step_init == 0 then
            me:set_animation(anims.buster_shoot(me))
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            s.hits = 0
            me.step_init = 4
            return
        end
        if s.hits == 0 then
            if me.sprite.steps >= 3 then
                s.hits = 1
                s.timer = 15
                battle.play_sound(SFX.spreader)
                local p = me.pos
                battle.effect(p, FX.spreader_flash, bit32.bxor(me.alliance, me.flip))
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local o = battle.spawn(HBURST_SHOT_KIND)
                    if o then
                        o.panel_x, o.panel_y = sx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = 0
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    end
                end
            end
        else
            s.timer -= 1
            if s.timer == 0 then
                me:exit_attack()
            end
        end
    end,
}

-- =============================================================================
-- 8 & 9. BubSprd (0x14E) & HeatSprd (0x14F): Family 6 (`0x080B14D2` -> AttackObj #2 `0x080D5E50`).
--        Non-dimming 300-dmg 3x3 Spreader prober (`regions.square`, `hit_mod=0`, `lockout=15`,
--        launch SFX `0x7D` + `0c-1c` muzzle flash, impact SFX `0xAE`/`0xA9`)!
-- =============================================================================
local HEAT_BURST = bullet.variant { region = regions.square, hit_mod = 0, effect = FX.heat_blast, sound = SFX.heat_blast }
local BUB_BURST = bullet.variant { region = regions.square, hit_mod = 0, effect = FX.bubble_splash, sound = SFX.freeze }

-- =============================================================================
-- 11. ElemSwrd (0x151, 0x080B180A..0x080B1894, 0x080B2F04):
--     4x 1x3 `regions.wide` slashes (Fire -> Aqua -> Elec -> Wood, 150 each, `hit_mod=0`,
--     blades `0c-08..0b`, slash `0c-0c` at `z+8px`, `22t` swing striking at tick 8 + `7t` recover)!
-- =============================================================================
local ELEM_IDS = { 1, 2, 3, 4 }
local ELEM_SPARKS = { sparks.fire, sparks.aqua, sparks.elec, sparks.wood }
local ELEM_BLADES = { swords.fire_blade, swords.aqua_blade, swords.elec_blade, swords.wood_blade }

type ElemSwrdState = { timer: number, swing_idx: number, stage: number }

local ELEMSWRD_ACTION = new.action {
    id = "elemswrd/action",
    state = { timer = "u16", swing_idx = "u8", stage = "u8" },
    update = function(me: Object, s: ElemSwrdState)
        if me.step_init == 0 then
            s.swing_idx = 1
            s.stage = 0
            s.timer = 0
            me:set_animation(anims.SWORD_SWING)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, ELEM_BLADES[1], "related", 0)
            battle.play_sound(SFX.sword)
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.stage == 0 then
            if s.timer == 8 then
                local idx = s.swing_idx
                local tx = me.panel_x + me.facing
                local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local z = int.i32(me.pos.z + 0x08_0000)
                if field.valid(tx, me.panel_y) then
                    hitbox.spawn(me, {
                        panel_x = tx,
                        panel_y = me.panel_y,
                        element = ELEM_IDS[idx],
                        z = z,
                        region = regions.wide,
                        hit_effect = ELEM_SPARKS[idx],
                        target = collision.hits_navis,
                        self_type = collision.slash,
                        damage = bit32.band(word, 0xFFFF),
                        stamina = bit32.rshift(word, 16),
                        hit_mod = 0,
                    })
                end
                local cx, cy = field.center(me.panel_x, me.panel_y)
                local fx_x = int.i32(cx + me.facing * 0x28_0000)
                battle.effect(Vec3.new(fx_x, cy, z), FX.wide_slash, bit32.bxor(me.alliance, me.flip))
            elseif s.timer >= 22 then
                if s.swing_idx < 4 then
                    s.swing_idx += 1
                    s.timer = 0
                    me:set_animation(anims.SWORD_SWING)
                    attachment.attach(me, ELEM_BLADES[s.swing_idx], "related", 0)
                    battle.play_sound(SFX.sword)
                else
                    s.stage = 1
                    s.timer = 0
                    me.related1 = nil
                    me:set_animation(anims.SWORD_RECOVER)
                end
            end
        else
            if s.timer >= 7 then
                me.related1 = nil
                me.overlay = nil
                me:exit_attack()
            end
        end
    end,
}

-- =============================================================================
-- 12. EvilCut (0x152, Family 41 sub=3 `0x080B373C..0x080B3932`, `0x080D65CC` rows `0x11, 0x12, 0x10`):
--     2-panel step-forward (`STEP_REQUIRE`/`STEP_FORBID`; `MOVE_DEPART`->`MOVE_ARRIVE` in place if blocked) ->
--     3 slashes:
--       1) `WideSwrd` (`regions.wide`, `0c-0c` anim 0 pal 0, `hit_mod=1`, SFX `0x75`)
--       2) `HeroSwrd` (`regions.line`, `0c-0c` anim 4 pal 2, `hit_mod=1`, SFX `0x75`)
--       3) `StepCros` (two independent diagonals, `0c-35` anim 0 pal 0, `hit_mod=3`, SFX `0x75`)
--     -> `SWORD_RECOVER` (`7t`) -> warp back!
-- =============================================================================
type EvilCutState = { timer: number, swing_idx: number, stage: number, home_x: number, home_y: number, stepped: boolean }

local EVILCUT_ACTION = new.action {
    id = "pa/evilcut-action",
    state = { timer = "u16", swing_idx = "u8", stage = "u8", home_x = "u8", home_y = "u8", stepped = "bool" },
    update = function(me: Object, s: EvilCutState)
        if me.step_init == 0 then
            me:open_counter_window()
            me:set_status("using_action", true)
            s.home_x, s.home_y = me.panel_x, me.panel_y
            s.timer = 0
            local dest_x, dest_y = me.panel_x + me.facing * 2, me.panel_y
            if me:can_move() and field.valid(dest_x, dest_y) and field.check(dest_x, dest_y, STEP_REQUIRE, STEP_FORBID) then
                s.stepped = true
                s.swing_idx = 1
                s.stage = 0
                me:reserve_panel(s.home_x, s.home_y)
                battle.effect(Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + 0x10_0000)), FX.step_depart)
                me.panel_x, me.panel_y = dest_x, dest_y
                me:set_coordinates_from_panel()
                me:update_collision_panels()
                battle.effect(Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + 0x10_0000)), FX.step_arrive)
                me:set_animation(anims.SWORD_SWING)
                attachment.attach(me, swords.blade, "related", 0)
                battle.play_sound(SFX.sword)
            else
                s.stepped = false
                s.stage = 2
                me:set_animation(anims.MOVE_DEPART)
            end
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.stage == 0 then
            if s.timer == 8 then
                local idx = s.swing_idx
                local tx = me.panel_x + me.facing
                local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local z = int.i32(me.pos.z + 0x08_0000)
                local reg = if idx == 1 then regions.wide elseif idx == 2 then regions.line else regions.rising
                local fx = if idx == 1 then FX.wide_slash elseif idx == 2 then FX.hero_slash else FX.cross_slash
                if field.valid(tx, me.panel_y) then
                    local hit = {
                        panel_x = tx,
                        panel_y = me.panel_y,
                        element = 0,
                        z = z,
                        region = reg,
                        hit_effect = sparks.shock,
                        target = collision.hits_navis,
                        self_type = collision.slash,
                        damage = bit32.band(word, 0xFFFF),
                        stamina = bit32.rshift(word, 16),
                        hit_mod = if idx == 3 then 3 else 1,
                    }
                    hitbox.spawn(me, hit)
                    if idx == 3 then
                        -- Like StepCros, both diagonals hit at their intersection (0x080B385E).
                        hit.region = regions.falling
                        hitbox.spawn(me, hit)
                    end
                end
                local cx, cy = field.center(me.panel_x, me.panel_y)
                local fx_x = int.i32(cx + me.facing * 0x28_0000)
                local pal = if idx == 2 then 2 else 0
                battle.effect(Vec3.new(fx_x, cy, z), fx, bit32.bxor(me.alliance, me.flip), pal)
                battle.palette_flash(0, 2, true, true)
            elseif s.timer >= 22 then
                if s.swing_idx < 3 then
                    s.swing_idx += 1
                    s.timer = 0
                    me:set_animation(anims.SWORD_SWING)
                    attachment.attach(me, swords.blade, "related", 0)
                    battle.play_sound(SFX.sword)
                else
                    s.stage = 1
                    s.timer = 0
                    me.related1 = nil
                    me:set_animation(anims.SWORD_RECOVER)
                end
            end
        elseif s.stage == 1 then
            if s.timer >= 7 then
                s.stage = 2
                s.timer = 0
                me.related1 = nil
                me:set_animation(anims.MOVE_DEPART)
            end
        elseif s.stage == 2 then
            if s.timer >= 4 then
                s.stage = 3
                s.timer = 0
                if s.stepped then
                    me:unreserve_panel(s.home_x, s.home_y)
                    me.panel_x, me.panel_y = s.home_x, s.home_y
                    me:set_coordinates_from_panel()
                    me:update_collision_panels()
                end
                me:set_animation(anims.MOVE_ARRIVE)
            end
        else
            if s.timer >= 4 then
                me.related1 = nil
                me.overlay = nil
                me:exit_attack()
            end
        end
    end,
}

-- =============================================================================
-- DeuxHero and 2xHero: the two actors at 0x080CF558 and 0x080CF860
-- replace the user. Only one of them emits the 25-tick damage pulses.
type HeroState = { max_hits: number, gunner: Object? }

local HERO_GUNNER = new.kind {
    id = "pa/2xhero-gunner",
    pool = "effect",
    update = function(me: Object)
        local owner = me.related1
        if not owner or not owner.active then
            me:free()
            return
        end
        if me.lifecycle == "init" then
            me:set_lifecycle("update")
        end
        me:update_sprite_while_dimmed()
    end,
}

local HERO_GLOWS = { [42] = FX.charge_start, [63] = FX.charge_mid, [84] = FX.charge_full }
local HERO_SPARK = new.effect { sprite = asset.sprite("hit-sparks"), anim = 0, palette = 0, steps = 5 }
local HERO_CHARGED = new.effect { sprite = asset.sprite("pink-flash"), anim = 1, palette = 0, steps = 12 }

-- Both actors draw a separate random target from the opponent's area.
local function hero_volley(me: Object, gunner: Object?, powered: boolean)
    local side = me.alliance
    local targets = panels.filtered_except(me, if side == 0 then 0x20 else 0, if side == 0 then 0 else 0x20)
    if #targets > 0 then
        local function pick(): Vec3
            local p = targets[battle.rng_positive() % #targets + 1]
            local x, y = field.center(panels.x(p), panels.y(p))
            return Vec3.new(x, y, 0)
        end
        local slash = pick()
        local palette = if powered then bit32.rshift(battle.rng(), 29) + 1 else 0
        battle.effect(slash, FX.wide_slash, side, palette)
        battle.play_sound(SFX.sword)
        navi_helpers.dim_effect(pick(), if powered then HERO_CHARGED else HERO_SPARK)
    end
    if gunner then
        navi_helpers.set_navi_anim(gunner, anims.buster_shoot(gunner))
    end
    battle.play_sound(SFX.buster)
end

local HERO_COMBO_KIND = new.kind {
    id = "pa/2xhero-controller",
    pool = "effect",
    state = { max_hits = "u8", gunner = "object" },
    update = navi_helpers.navi_phases {
        name = "2xHero",
        no_anti_navi = true,
        user_stays = true,
        plain_show_user = true,
        post_wait = 15,
        check_spawn = function(me: Object): boolean
            return navi_helpers.panel_free_of_opp_actors(me.panel_x, me.panel_y, me.alliance)
        end,
        appear = function(me: Object): boolean
            local s = me.state :: HeroState
            if me.phase_init == 0 then
                local gunner = battle.spawn(HERO_GUNNER)
                s.gunner = gunner
                navi_helpers.begin_navi(me, SPR.protoman, 0, false, true, false, 0, gunner == nil)
                local cx, cy = me.pos.x, me.pos.y
                local dx = me.facing * 0x0A_0000
                me.pos = Vec3.new(cx - dx, cy - 0x08_0000, 0)
                navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), navi_helpers.WARP_IN_FX)
                if gunner then
                    gunner.alliance = me.alliance
                    gunner.panel_x, gunner.panel_y = me.panel_x, me.panel_y
                    navi_helpers.begin_navi(gunner, SPR.megaman, anims.idle(me), true, true, true, 0, true)
                    gunner.related1 = me
                    gunner.pos = Vec3.new(cx + dx, cy + 0x08_0000, 0)
                    local user = me.related1 or battle.player(me.alliance)
                    if user then
                        looks.copy(gunner.sprite, user.sprite, "palette")
                    end
                end
                me.timer = 0
                me.phase_init = 4
            end
            -- ProtoMan's 30t entrance, 10t settle, rendezvous, then three
            -- timed glows. Each countdown starts on its own setup tick.
            local glow = HERO_GLOWS[me.timer]
            if glow then
                if me.timer == 42 then
                    battle.play_sound(SFX.charge)
                end
                navi_helpers.dim_effect(me.pos, glow)
                local gunner = s.gunner
                if gunner then
                    navi_helpers.dim_effect(gunner.pos, glow)
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            return me.timer >= 110
        end,
        effect = function(me: Object)
            local s = me.state :: HeroState
            if me.phase_init == 0 then
                me.timer = 0
                me.phase_init = 4
            end
            local last_hit = (s.max_hits - 1) * 25
            local powered = s.max_hits == 10
            if me.timer <= last_hit and (me.timer + 1) % (if powered then 10 else 20) == 0 then
                hero_volley(me, s.gunner, powered)
            end
            if me.timer <= last_hit and me.timer % 25 == 0 then
                navi_helpers.set_navi_anim(me, 5)
                dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.other_area[me.alliance],
                    hit_effect = nil,
                    target = collision.hits_navis,
                    self_type = collision.slash,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
            end
            me:update_sprite_while_dimmed()
            if me.timer == last_hit + 31 then
                local gunner = s.gunner
                if gunner then
                    gunner:free()
                    s.gunner = nil
                end
                local user = me.related1 or battle.player(me.alliance)
                if user then
                    dimming.show_user(user)
                end
                navi_helpers.end_navi(me)
                return
            end
            me.timer += 1
        end,
        leave = function(me: Object): boolean
            if me.phase_init == 0 then
                me.visible = false
                navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), navi_helpers.WARP_OUT_FX)
                me.phase_init = 4
                me.timer = 16 -- Check the last frame, then wait 15t (0x080CFB16).
                return false
            end
            me.timer -= 1
            return me.timer == 0
        end,
    },
}

local function hero_combo_hook(max_hits: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dim_spawn(HERO_COMBO_KIND, user, spec, true)
        if o then
            (o.state :: HeroState).max_hits = max_hits
        end
        return o
    end
end


return {
    make_zeta_action = make_zeta_action,
    TIMEBOM_CTRL = TIMEBOM_CTRL,
    HBURST_ACTION = HBURST_ACTION,
    HEAT_BURST = HEAT_BURST,
    BUB_BURST = BUB_BURST,
    ELEMSWRD_ACTION = ELEMSWRD_ACTION,
    EVILCUT_ACTION = EVILCUT_ACTION,
    hero_combo_hook = hero_combo_hook,
}
