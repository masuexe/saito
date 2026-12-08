--!strict
-- EXE3 Complete Program Advances (all 32 PAs: 0x140..0x15F) + BassGS Giga chip (0x138).
-- ROM-verified against A6BE (`bn3.gba`) PA Recipe Tables (0x0800D564..0x0800D758) and behavior handlers.

local anims = require("../lib/anims")
local antis = require("./anti")
local api = require("../rules/api")
local attachment = require("../objects/attachment")
local barrier_chips = require("./barrier")
local barriers = require("../lib/barriers")
local blades = require("./sword")
local bullet = require("../objects/bullet")
local cannons = require("./cannon")
local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local hitbox = require("../lib/hitbox")
local looks = require("@exelib/looks")
local magnums = require("./magnum")
local mega = require("./mega")
local metagels = require("./metagel")
local navi_helpers = require("./navis/helpers")
local navis = require("./navis")
local poisons = require("./poison")
local poison_statue = require("./poison/statue")
local punches = require("./punch")
local recovs = require("./recov")
local regions = require("@exelib/regions")
local rockcubes = require("./rockcube")
local shuriken = require("../objects/shuriken")
local sparks = require("../lib/sparks")
local spreader_lib = require("./spreader/spreader")
local spreaders = require("./spreader")
local stages = require("./stage")
local swords = require("../lib/swords")
local traps = require("./trap")
local utilities = require("./utility")
local yoyos = require("./yoyo")
local zeta = require("../lib/zeta")
local panels = require("@exelib/panels")

local STEP_REQUIRE, STEP_FORBID = 0x00010000, 0x38000000
local SWORD_HIT = { hits = collision.hits_navis, is = collision.slash }
local PA_CODES = { "A", "B", "C", "D", "E", "*" }

local SPR = {
    megaman = asset.sprite("megaman"), -- 00-00
    gutsman = asset.sprite("gutsman"), -- 08-08
    protoman = asset.sprite("protoman"), -- 08-09
    bowlman = asset.sprite("bowlman"), -- 08-0E
    bass = asset.sprite("bass"), -- 08-12
    shield = asset.sprite("reflector-shield"), -- 0c-03
    sword_slash = asset.sprite("sword-slash"), -- 0c-0c
    big_slash = asset.sprite("big-slash"), -- 0c-0d
    spreader_flash = asset.sprite("spreader-flash"), -- 0c-1c
    hyper_rat = asset.sprite("hyper-rat"), -- 0c-1f
    cross_slash = asset.sprite("nobeam"), -- 0c-35
    timebom_plus = asset.sprite("fan-alt"), -- 0c-39
    metagel = asset.sprite("metagel-obj"), -- 04-1c
    boulder = asset.sprite("drill-boulder"), -- 10-35
    bowl_ball = asset.sprite("mistman"), -- 10-44
    bass_vanish = asset.sprite("bass-vanish"), -- 10-54
    bass_vanish_beam = asset.sprite("bass-vanish-beam"), -- 10-55
    shield_look = attachment.look { sprite = asset.sprite("reflector-shield"), palette = 0 },
}

local FX = {
    big_slash = new.effect { sprite = SPR.big_slash, anim = 0, palette = 0, steps = 15 },
    wide_slash = new.effect { sprite = SPR.sword_slash, anim = 0, palette = 0, steps = 15 },
    hero_slash = new.effect { sprite = SPR.sword_slash, anim = 4, palette = 2, steps = 15 },
    cross_slash = new.effect { sprite = SPR.cross_slash, anim = 0, palette = 0, steps = 15 },
    spreader_flash = new.effect { sprite = SPR.spreader_flash, anim = 0, palette = 0, steps = 7 },
    hburst_puff = new.effect { sprite = asset.sprite("puff"), anim = 1, palette = 0, steps = 8 },
    blast = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 },
    burst = new.effect { sprite = asset.sprite("burst"), anim = 0, palette = 0, steps = 19 },
    impact = new.effect { sprite = asset.sprite("impact"), anim = 0, palette = 0, steps = 18 },
    puff = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 },
    heat_blast = new.effect { sprite = asset.sprite("heat-blast"), anim = 0, palette = 0, steps = 36 },
    bubble_splash = new.effect { sprite = asset.sprite("bubble-splash"), anim = 0, palette = 0, steps = 26 },
    ground_crack = new.effect { sprite = asset.sprite("ground-crack"), anim = 0, palette = 0, steps = 22 },
    step_depart = new.effect { sprite = asset.sprite("immobilized"), anim = 2, palette = 0, steps = 4 },
    step_arrive = new.effect { sprite = asset.sprite("immobilized"), anim = 3, palette = 0, steps = 4 },
    vanish_flash = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 4 },
    shield_fade = new.effect { sprite = SPR.shield, anim = 7, palette = 0, steps = 7 },
    charge_glow = new.effect { sprite = asset.sprite("charge-glow"), anim = 0, palette = 0, steps = 60 },
}

local SFX = {
    buster = asset.sound("buster-shot"), -- 0x6E
    sword = asset.sound("sword-swing"), -- 0x75
    blast = asset.sound("hit-bomb"), -- 0x76
    spreader = asset.sound("spreader"), -- 0x7D
    timebomb_tick = asset.sound("timebomb-tick"), -- 0x8A
    timebomb_last = asset.sound("timebomb-last"), -- 0x8B
    shield = asset.sound("shield"), -- 0x8C
    appear = asset.sound("appear"), -- 0x92
    fade = asset.sound("fade"), -- 0x93
    burst = asset.sound("burst"), -- 0x94
    boulder_land = asset.sound("boulder-land"), -- 0x95
    heat_blast = asset.sound("heat-blast"), -- 0xA9
    bubble = asset.sound("bubble"), -- 0xAC
    freeze = asset.sound("freeze"), -- 0xAE
    zapring = asset.sound("zapring"), -- 0xB0
    charge = asset.sound("buster-charge"), -- 0xB5
    flash = asset.sound("flashman-flash"), -- 0xC5
    vanish = asset.sound("vanish-beam"), -- 0xD3
    big_sword = asset.sound("big-sword-swing"), -- 0xD6
    quake = asset.sound("quake"), -- 0xD8
    metagel_fall = asset.sound("metagel-fall"), -- 0xDA
    bass_burst = asset.sound("bass-burst"), -- 0xE0
    mstrstyl_finish = asset.sound("mstrstyl-finish"), -- 0xE6
    bonus = asset.sound("damage-bonus"), -- 0xED
    antiswrd = asset.sound("antiswrd-counter"), -- 0x109
    bite = asset.sound("crsshld-bite"), -- 0x111
    guard = asset.sound("guard"), -- 0x112
}

local VANISHING_WORLD_OFFSETS: { { number } } = {
    { 1, 0 },
    { 2, -1 },
    { 2, 0 },
    { 2, 1 },
    { 3, -1 },
    { 3, 0 },
    { 3, 1 },
    { 4, 0 },
}

local VANISHING_WORLD_REGION = new.region {
    panels = VANISHING_WORLD_OFFSETS,
}

local function dim_hitbox(owner: Object, spec: HitboxSpec)
    hitbox.dim(owner, spec)
end

local function dim_spawn(kind: Kind, user: Object, spec: DimmingChipSpec, side_only: boolean?): Object?
    local o = dimming_chips.spawn(kind, user, spec, side_only)
    if o and spec.bonus ~= 0 then
        o:set_damage_word(dimming_chips.damage_plus(o, spec.bonus))
    end
    return o
end

local function enemy_target(side: number): (number, number)
    local opp = battle.player(bit32.bxor(side, 1))
    if opp and not opp:status("dead") then
        return opp.panel_x, opp.panel_y
    end
    local actors = battle.alive_actors(bit32.bxor(side, 1))
    if #actors > 0 then
        return actors[1].panel_x, actors[1].panel_y
    end
    return if side == 0 then 5 else 2, 2
end

local function random_enemy_free_panel(side: number): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local list: { number } = {}
    for y = 1, 3 do
        for x = 1, 6 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and field.check(x, y, panels.SOLID, panels.OCCUPIED) then
                table.insert(list, bit32.bor(x, bit32.lshift(y, 4)))
            end
        end
    end
    if #list == 0 then
        return nil, nil
    end
    local pick = list[(battle.rng_positive() % #list) + 1]
    return bit32.band(pick, 7), bit32.rshift(pick, 4)
end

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
                self_type = collision.piercing,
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
--    on touching a target, triggers 5 alternating `regions.x`/`regions.plus` piercing blasts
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
                        self_type = collision.piercing,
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
                        self_type = collision.piercing,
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
--       3) `StepCros` (`regions.x`, `0c-35` anim 0 pal 0, `hit_mod=3`, SFX `0x75`)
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
                local reg = if idx == 1 then regions.wide elseif idx == 2 then regions.line else regions.x
                local fx = if idx == 1 then FX.wide_slash elseif idx == 2 then FX.hero_slash else FX.cross_slash
                if field.valid(tx, me.panel_y) then
                    hitbox.spawn(me, {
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
                    })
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
-- 13 & 14. 2xHero (0x153, 10 hits, 10t slash FX) & DeuxHero (0x15C, 7 hits, 20t slash FX):
--   Family 0x0C (`eff 0x41`, `0x080FD2B8`, `0x080CF774..0x080CFC6A`, NO AntiNavi, checks
--   `panel_free_of_opp_actors` at `0x080FD382`): MegaMan stays visible alongside ProtoMan (`08-09`),
--   hitting ENTIRE ENEMY AREA (`regions.other_area`) every 25t (`0x19` at `0x080CFA8C`) with
--   `piercing_slash_break`, `hit_mod=3`!
-- =============================================================================
type HeroState = { hits: number, max_hits: number }

local function random_opp_area_panel(side: number): (number, number)
    local opp_side = bit32.bxor(side, 1)
    local list: { number } = {}
    for y = 1, 3 do
        for x = 1, 6 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and p.kind ~= "missing" then
                table.insert(list, bit32.bor(x, bit32.lshift(y, 4)))
            end
        end
    end
    if #list == 0 then
        return enemy_target(side)
    end
    local pick = list[(battle.rng_positive() % #list) + 1]
    return bit32.band(pick, 7), bit32.rshift(pick, 4)
end

local HERO_COMBO_KIND = new.kind {
    id = "pa/2xhero-controller",
    pool = "effect",
    state = { hits = "u8", max_hits = "u8" },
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
            if me.phase_init == 0 then
                navi_helpers.begin_navi(me, SPR.protoman, 4, false, true, false, 0, true)
                me.pos = Vec3.new(int.i32(me.pos.x - me.facing * 0x0A_0000), int.i32(me.pos.y - 0x08_0000), 0)
                navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), navi_helpers.WARP_IN_FX)
                me.timer = 0
                me.phase_init = 4
            elseif me.timer == 2 then
                navi_helpers.set_navi_anim(me, 0)
            elseif me.timer == 41 then
                battle.play_sound(SFX.charge)
                battle.palette_flash(1, 14, true, true)
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            return me.timer >= 65
        end,
        effect = function(me: Object)
            local s = me.state :: HeroState
            if me.phase_init == 0 then
                me.timer = 0
                s.hits = 0
                me.phase_init = 4
            end
            local is_2x = s.max_hits >= 10
            local fx_interval = if is_2x then 10 else 20
            if me.timer > 0 and me.timer % fx_interval == 0 and s.hits < s.max_hits then
                local rx, ry = random_opp_area_panel(me.alliance)
                local cx, cy = field.center(rx, ry)
                local pal = if is_2x then (battle.rng_positive() % 8) + 1 else 0
                local fx_obj = battle.effect(Vec3.new(cx, cy, 0), FX.wide_slash, me.alliance, pal)
                if fx_obj then
                    fx_obj.run_while_dimmed = true
                end
                battle.play_sound(SFX.sword)
            end
            if me.timer % 25 == 0 and s.hits < s.max_hits then
                s.hits += 1
                local region = regions.other_area[me.alliance]
                me.anim, me.anim_loaded = 5, 0xFF
                dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = region,
                    hit_effect = sparks.heavy,
                    target = collision.hits_navis,
                    self_type = collision.piercing_slash_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.play_sound(SFX.sword)
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if s.hits >= s.max_hits and me.timer >= (s.max_hits - 1) * 25 + 30 then
                navi_helpers.end_navi(me)
            end
        end,
        leave = navi_helpers.leave_beam(3, 15),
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

-- =============================================================================
-- 15. HyperRat (0x154, Family 38 sub=3 `0x080B2BE4` -> AttackObj 0x23 `0x080D9C50..0x080D9E96`):
--     Non-dimming invulnerable Ratton missile (`0c-1f` pal 1, `shadow="with_sprite"`,
--     `flip=alliance` since `0c-1f` faces right, 4 px/t = 10t/x-panel & 6t/y-panel, turns
--     once vertically at panel center toward enemy, 500 Null `collision.attack`, `hit_mod=2`,
--     SFX `0xB0`/`0x76`, `shake_camera(1, 20)`, `lockout=10`)!
-- =============================================================================
type HyperRatState = { turned: boolean, dir_x: number, dir_y: number, step_left: number }

local function hyperrat_try_turn(me: Object, s: HyperRatState)
    if s.turned then
        return
    end
    local opp_side = bit32.bxor(me.alliance, 1)
    for _, opp in battle.alive_actors(opp_side) do
        if not opp:status("dead") and opp.panel_y ~= me.panel_y then
            if (opp.panel_x - me.panel_x) * me.facing <= 0 then
                s.turned = true
                s.dir_x = 0
                s.dir_y = if opp.panel_y > me.panel_y then 1 else -1
                return
            end
        end
    end
end

local HYPERRAT_KIND = new.kind {
    id = "pa/hyperrat-missile",
    pool = "attack",
    state = { turned = "bool", dir_x = "i8", dir_y = "i8", step_left = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                if field.valid(me.panel_x, me.panel_y) then
                    local cx, cy = field.center(me.panel_x, me.panel_y)
                    battle.effect(Vec3.new(cx, cy, 0x04_0000), FX.puff)
                end
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.hyper_rat)
            sp.shadow = "with_sprite"
            sp.palette = 1 -- ROM 0x080D9C44: 0c-1F pal 1!
            sp:set_flip(me.alliance) -- ROM 0x080D9C8C: 0c-1F faces right!
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local s = me.state :: HyperRatState
            s.turned = false
            s.dir_x = me.facing
            s.dir_y = 0
            hyperrat_try_turn(me, s)
            s.step_left = if s.dir_x ~= 0 then 10 else 6
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 2)
            me.collision:set_hit_effect(sparks.blast)
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            battle.play_sound(SFX.zapring) -- ROM 0xB0
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                if c.hit_flags ~= 0 then
                    battle.effect(me.pos, FX.blast)
                    battle.effect(me.pos, FX.burst)
                    battle.play_sound(SFX.blast)
                    battle.shake_camera(1, 20)
                end
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: HyperRatState
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + s.dir_x * 0x04_0000), int.i32(p.y + s.dir_y * 0x04_0000), p.z)
            s.step_left -= 1
            if s.step_left == 0 then
                me.panel_x = int.u8(me.panel_x + s.dir_x)
                me.panel_y = int.u8(me.panel_y + s.dir_y)
                if not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                    if field.valid(me.panel_x, me.panel_y) then
                        local cx, cy = field.center(me.panel_x, me.panel_y)
                        battle.effect(Vec3.new(cx, cy, 0x04_0000), FX.puff)
                    else
                        battle.effect(me.pos, FX.puff)
                    end
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                hyperrat_try_turn(me, s)
                s.step_left = if s.dir_x ~= 0 then 10 else 6
            end
            field.highlight(me.panel_x, me.panel_y)
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local HYPERRAT_ACTION = new.action {
    id = "pa/hyperrat-action",
    state = { timer = "u16", hits = "u8" },
    update = function(me: Object, s: PaActState)
        if me.step_init == 0 then
            me:set_animation(anims.THROW_LOW)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 11 then
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) and field.solid(sx, me.panel_y) then
                local o = battle.spawn(HYPERRAT_KIND)
                if o then
                    o.panel_x, o.panel_y = sx, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 0
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                end
            elseif field.valid(sx, me.panel_y) then
                local cx, cy = field.center(sx, me.panel_y)
                battle.effect(Vec3.new(cx, cy, 0x04_0000), FX.puff)
            end
        elseif s.timer >= 34 then
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 16. EverCrse (0x155, Family 3 sub=6 `0x080B12D4` -> AttackObj 0x44 `0x080DE380` variant 3
--     -> AttackObj 0x71 `0x080E4D68`):
--     26t CrsShld guard (`0c-03` anim 6 pal 0, SFX `0x8C`). If unhit, plays `0c-03` anim 7 fade (`6t`).
--     If hit during the 26t window, plays SFX `0x112`, fires initial `0c-03` anim 9->10 pal 0 bite
--     (`12 px/t`, `hit_mod=0`, SFX `0x111`), and ONLY when that initial bite connects and finishes
--     `anim 10` (`12t`, `0x080DE4F8`), spawns haunting `EVERCRSE_HAUNT_KIND` (`600` non-dimmed ticks
--     in owner obstacle slot, teleporting onto a random live enemy every `30t` to bite with `anim 10`)!
-- =============================================================================
type EverHauntState = { life: number, cooldown: number, stage: number }

local EVERCRSE_HAUNT_KIND = new.kind {
    id = "pa/evercrse-haunt",
    pool = "attack",
    state = { life = "u16", cooldown = "u8", stage = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = false
            local sp = me.sprite
            sp:load(SPR.shield)
            sp.shadow = "with_sprite"
            sp.palette = 0
            sp:set_flip(me.alliance)
            me.hp, me.max_hp = 1, 1
            local s = me.state :: EverHauntState
            s.life = 600
            s.cooldown = 30
            s.stage = 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or me.hp == 0 then
                c:set_region(nil)
                me.visible = false
                obstacle.unregister(me)
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:set_region(nil)
                c:present()
                return
            end
            local s = me.state :: EverHauntState
            s.life -= 1
            if s.life == 0 then
                c:set_region(nil)
                me.visible = false
                obstacle.unregister(me)
                me:set_lifecycle("destroy")
                return
            end
            if s.stage == 0 then
                c:set_region(nil)
                s.cooldown -= 1
                if s.cooldown == 0 then
                    s.cooldown = 30
                    local opp_side = bit32.bxor(me.alliance, 1)
                    local actors = battle.alive_actors(opp_side)
                    local cands: { Object } = {}
                    for _, a in actors do
                        if not a:status("dead") and field.valid(a.panel_x, a.panel_y) then
                            table.insert(cands, a)
                        end
                    end
                    if #cands > 0 then
                        local pick = cands[(battle.rng_positive() % #cands) + 1]
                        me.panel_x, me.panel_y = pick.panel_x, pick.panel_y
                        c.panel_x, c.panel_y = pick.panel_x, pick.panel_y
                        me:set_coordinates_from_panel()
                        me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                        me.visible = true
                        me.anim, me.anim_loaded = 10, 0xFF
                        s.stage = 1
                    end
                end
            elseif s.stage == 1 then
                if me.sprite.steps >= 8 then
                    c:set_region(regions.single)
                    battle.play_sound(SFX.bite)
                    s.stage = 2
                else
                    c:set_region(nil)
                end
            else
                c:set_region(nil)
                if me.sprite.steps >= 12 then
                    me.visible = false
                    s.stage = 0
                end
            end
            c:present()
            if me.visible then
                me:update_sprite()
            end
        else
            me:destroy()
        end
    end,
}

type EverBiteState = { stage: number, full_dmg: number }

local EVERCRSE_BITE_KIND = new.kind {
    id = "pa/evercrse-initial-bite",
    pool = "attack",
    state = { stage = "u8", full_dmg = "u32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.shield)
            sp.shadow = "with_sprite"
            sp.palette = 0
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 9, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:set_damage_word(0)
            me:setup_collision(collision.nothing, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local s = me.state :: EverBiteState
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.stage == 0 then
                if c.hit_flags ~= 0 then
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                    me.anim, me.anim_loaded = 10, 0xFF
                    s.stage = 1
                else
                    local p = me.pos
                    me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0C_0000), p.y, 0)
                    local nx, ny = field.panel_at(me.pos.x, me.pos.y, me.alliance)
                    me.panel_x, me.panel_y = nx, ny
                    c.panel_x, c.panel_y = nx, ny
                    if not field.valid(nx, ny) then
                        c:set_region(nil)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                end
            elseif s.stage == 1 then
                if me.sprite.steps >= 8 then
                    me:set_damage_word(s.full_dmg)
                    me:setup_collision(collision.attack, collision.hits_navis, 0)
                    c:set_hit_effect(sparks.heavy)
                    c:set_region(regions.single)
                    battle.play_sound(SFX.bite)
                    s.stage = 2
                end
            else
                c:set_region(nil)
                if me.sprite.steps >= 12 then
                    -- ROM 0x080DE4F8: initial bite completed -> arm 600-tick haunting curse!
                    local h = battle.spawn(EVERCRSE_HAUNT_KIND)
                    if h then
                        h.alliance, h.flip = me.alliance, me.flip
                        h.element = 0
                        h:set_damage_word(s.full_dmg)
                        obstacle.register(h, me.alliance, 1)
                    end
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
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

local EVERCRSE_ACTION = new.action {
    id = "pa/evercrse-action",
    state = { timer = "u16", hits = "u8" },
    update = function(me: Object, s: PaActState)
        if me.step_init == 0 then
            me:set_animation(anims.idle(me))
            me:set_status("guard", true)
            me:set_status("using_action", true)
            attachment.attach(me, SPR.shield_look, "related", 6)
            battle.play_sound(SFX.shield)
            s.timer = 0
            s.hits = 0
            me.step_init = 4
            return
        end
        if s.hits == 0 and me.collision.guard_dirs ~= 0 then
            s.hits = 1
            me.related1 = nil
            me:set_status("guard", false)
            battle.play_sound(SFX.guard)
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) then
                local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local b = battle.spawn(EVERCRSE_BITE_KIND)
                if b then
                    b.panel_x, b.panel_y = sx, me.panel_y
                    b.alliance, b.flip = me.alliance, me.flip
                    b.element = 0
                    local bs = b.state :: EverBiteState
                    bs.stage = 0
                    bs.full_dmg = dmg
                end
            end
            s.timer = 26
        end
        s.timer += 1
        if s.hits == 0 and s.timer == 26 then
            me.related1 = nil
            me:set_status("guard", false)
            battle.effect(me.pos, FX.shield_fade, bit32.bxor(me.alliance, me.flip))
        elseif s.timer >= 32 then
            me.related1 = nil
            me:set_status("guard", false)
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 17. GelRain (0x156, `0x080FDD48..0x080FDEC2` -> AttackObj 0x3D `0x080DD580`):
--     Dynamically scans the front-most column containing any enemy-owned panel
--     (`0x0800BA80`, `req/forbid = 0x20/0x00` for side 0, `0x00/0x20` for side 1 — does NOT
--     skip enemy-occupied panels!), dropping up to 6 MetaGel objects (`04-1c`, random pal `0..3`,
--     `z=256px` at `-8 px/t`, `32t` apart, SFX `0xDA`/`0xAC`), 150 Aqua `collision.thrown`
--     (`hit_mod=3`), advancing to the next front-most enemy column once a column's initial count
--     has been dropped (or re-targeting remaining enemy panels in that column if blocked), then
--     waiting 60t (`0x3C`) before undimming.
-- =============================================================================
type GelDropState = { pal: number }

local function gel_stays(x: number, y: number, side: number): boolean
    if side == 0 then
        return field.check(x, y, 0x30, panels.OCCUPIED)
    end
    return field.check(x, y, 0x10, 0x3F88_00A0)
end

local function gel_may_take(x: number, y: number, side: number): boolean
    local pnl = field.panel(x, y)
    if not pnl or pnl.kind == "missing" then
        return false
    end
    if side == 0 then
        return field.check(x, y, 0x20, panels.OCCUPIED)
    end
    return field.check(x, y, 0x00, 0x3F88_00A0)
end

local function gel_is_enemy_panel(x: number, y: number, side: number): boolean
    if side == 0 then
        return field.check(x, y, 0x20, 0x00)
    end
    return field.check(x, y, 0x00, 0x20)
end

local function gel_find_front_enemy_column(side: number): number
    local start_x = if side == 0 then 1 else 6
    local step_x = if side == 0 then 1 else -1
    local x = start_x
    for _ = 1, 6 do
        for y = 1, 3 do
            if gel_is_enemy_panel(x, y, side) then
                return x
            end
        end
        x += step_x
    end
    return 0
end

local function gel_count_enemy_in_column(x: number, side: number): number
    local n = 0
    for y = 1, 3 do
        if gel_is_enemy_panel(x, y, side) then
            n += 1
        end
    end
    return n
end

local function tick_gelrain_drop(me: Object)
    if battle.over() then
        me.lifecycle = "destroy"
        return
    end
    local a = me.action
    if a == 0 then
        local p = me.pos
        local nz = int.i32(p.z - 0x08_0000)
        me.pos = Vec3.new(p.x, p.y, nz)
        if nz > 0 then
            me:update_sprite()
            return
        end
        me.pos = Vec3.new(p.x, p.y, 0)
        battle.play_sound(SFX.bubble)
        local x, y = me.panel_x, me.panel_y
        dim_hitbox(me, {
            panel_x = x,
            panel_y = y,
            element = 2,
            z = 0,
            region = regions.single,
            hit_effect = sparks.aqua,
            target = collision.hits_navis,
            self_type = collision.thrown,
            damage = me.damage,
            stamina = me.stamina,
            hit_mod = 3,
        })
        if not gel_stays(x, y, me.alliance) then
            battle.effect(Vec3.new(p.x, p.y, 0x10_0000), FX.vanish_flash)
            me:free()
            return
        end
        if gel_may_take(x, y, me.alliance) then
            field.set_alliance(x, y, me.alliance)
            field.set_column_timer(x, 0x708)
        end
        me.action = 4
    elseif a == 4 then
        me.anim = 3
        me.action = 8
    elseif a == 8 then
        local done = if me.sprite.animation == 3
            then me.sprite.steps >= 12
            else me.sprite.steps >= 24
        if done then
            me.anim = 0
            me.timer = 60
            me.action = 12
        end
    else
        local t = me.timer - 1
        me.timer = int.u16(t)
        if t <= 0 then
            local p = me.pos
            battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), FX.vanish_flash)
            me.lifecycle = "destroy"
            return
        end
    end
    me:update_sprite()
end

local GELRAIN_DROP_KIND = new.kind {
    id = "pa/gelrain-drop",
    pool = "attack",
    state = { pal = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: GelDropState
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.metagel)
            sp.shadow = "with_sprite"
            sp.palette = s.pal
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 2, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0x100_0000)
            battle.play_sound(SFX.metagel_fall)
            me:set_lifecycle("update")
            tick_gelrain_drop(me)
        elseif l == "update" then
            tick_gelrain_drop(me)
        else
            me:free()
        end
    end,
}

type GelCtrlState = { drops_left: number, col_x: number, row_y: number, col_left: number }

local GELRAIN_KIND = new.kind {
    id = "pa/gelrain-controller",
    pool = "effect",
    state = { drops_left = "i8", col_x = "u8", row_y = "u8", col_left = "i8" },
    update = dimming_chips.phases {
        name = "GelRain",
        effect = function(me: Object)
            local s = me.state :: GelCtrlState
            if me.phase == 0 then
                s.drops_left = 6
                s.row_y = 1
                local col = gel_find_front_enemy_column(me.alliance)
                s.col_x = col
                if col == 0 then
                    me.timer = 60
                    me.phase = 8
                    return
                end
                local cnt = gel_count_enemy_in_column(col, me.alliance)
                s.col_left = cnt
                if cnt == 0 then
                    me.timer = 60
                    me.phase = 8
                    return
                end
                me.timer = 1
                me.phase = 4
            end
            if me.phase == 4 then
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t > 0 then
                    return
                end
                me.timer = 32
                s.drops_left -= 1
                if s.drops_left < 0 then
                    me.timer = 60
                    me.phase = 8
                    return
                end
                s.col_left -= 1
                if s.col_left < 0 then
                    s.row_y = 1
                    local col = gel_find_front_enemy_column(me.alliance)
                    s.col_x = col
                    if col == 0 then
                        me.timer = 60
                        me.phase = 8
                        return
                    end
                    local cnt = gel_count_enemy_in_column(col, me.alliance)
                    s.col_left = cnt - 1
                    if s.col_left < 0 then
                        me.timer = 60
                        me.phase = 8
                        return
                    end
                end
                local pal = battle.rng_positive() % 4
                local y = s.row_y
                while y <= 3 and not gel_is_enemy_panel(s.col_x, y, me.alliance) do
                    y += 1
                end
                if y > 3 then
                    me.timer = 60
                    me.phase = 8
                    return
                end
                local g = battle.spawn(GELRAIN_DROP_KIND, Vec3.zero)
                if g then
                    g.panel_x, g.panel_y = s.col_x, y
                    g.alliance = me.alliance
                    g.element = 2
                    g.run_while_dimmed = true
                    g:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    ;(g.state :: GelDropState).pal = pal
                end
                y += 1
                if y > 3 then
                    y = 1
                end
                s.row_y = y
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

-- =============================================================================
-- 18. PoisPhar (0x157): 300-HP destructible Pharaoh statue (`0c-29` anim 1 pal 0, 6000t, 1 HP/t)!
-- =============================================================================
local POISPHAR_CTRL = new.kind {
    id = "pa/poisphar-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "PoisPhar",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local user = me.related1
                if user then
                    local tx = user.panel_x + user.facing
                    local ty = user.panel_y
                    if field.valid(tx, ty) then
                        poison_statue.spawn(user, tx, ty, 300, 1, 1, 0)
                    end
                end
                me.timer = 90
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
-- 19. BodyGrd (0x158, `0x080FDEC4` -> EffectObj 0x2C `0x080F0C68`):
--     Registers in owner obstacle slot (`0x080FDF0A`), undims after 20t, then throws
--     18 shurikens (`18 x (100+bonus)` dmg) every 20 non-dimmed ticks, ALL `hit_mod=1`!
-- =============================================================================
type StrikerState = { left: number, tick: number }

local BODYGRD_STRIKER = new.kind {
    id = "pa/bodygrd-striker",
    pool = "effect",
    state = { left = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.hp, me.max_hp = 1, 1
            local s = me.state :: StrikerState
            s.left = 18 -- ROM 0x080F0CBA: [r5+0x22] = 19 -> 18 shurikens!
            s.tick = 20
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() or me.hp == 0 then
                obstacle.unregister(me)
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: StrikerState
            s.tick -= 1
            if s.tick == 0 then
                if s.left > 0 then
                    s.left -= 1
                    s.tick = 20
                    local tx, ty = shuriken.target_enemy(me)
                    if tx and ty then
                        shuriken.spawn(me, tx, ty, 0, 1, me.damage) -- ALL 18 hits hit_mod=1!
                    end
                end
                if s.left == 0 then
                    obstacle.unregister(me)
                    me:set_lifecycle("destroy")
                end
            end
        else
            me:destroy()
        end
    end,
}

local BODYGRD_CTRL = new.kind {
    id = "pa/bodygrd-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "BodyGrd",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local o = battle.spawn(BODYGRD_STRIKER)
                if o then
                    o.alliance, o.flip = me.alliance, me.flip
                    o:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    obstacle.register(o, me.alliance, 1)
                end
                me.timer = 20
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
-- 21. BigHeart (0x15A): DimDispatch[0x07] Param1=5 (skips AntiNavi at 0x08008F86)!
--     Summons Roll (`10-14`), sky-teleports in front of nearest enemy ahead, performs
--     3 rounds of 3 whip hits (`9x50 = 450`, `collision.attack`, `hit_mod = 3`),
--     sky-leaps out, recalls MegaMan, and drops giant `10-17` heart healing 300 HP!
-- =============================================================================
local BIGHEART_KIND = navi_helpers.make_roll_controller("pa/bigheart-controller", "BigHeart", true, 3, 300)

-- =============================================================================
-- 22. GtsShoot (0x15B, `0x080FC2C4` -> ActorObj 0x42 `0x080C8688` -> AttackObj 0x72 `0x080E4FA8`):
--     NO AntiNavi; checks `panel_free_of_opp_actors` & `field.solid` in PRE_WAIT (`0x080FC376`, `0x080FC398`).
--     GutsMan (`08-08`) materializes for 37t behind MegaMan, hides real MegaMan, and hurls `00-00`
--     (`flip=alliance`, Style palette, `anim 0x31` 14t windup -> `anim 0x32` 10 px/t, SFX `0x94`)
--     for `300 + bonus` Null breaking (`hit_mod=3`)!
-- =============================================================================
type GtsProjState = { stage: number }

local GTSSHOOT_PROJ_KIND = new.kind {
    id = "pa/gtsshoot-megaman",
    pool = "attack",
    state = { stage = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.megaman)
            sp.shadow = "ground"
            local user = battle.player(me.alliance)
            if user then
                looks.copy(sp, user.sprite, "palette")
            end
            -- ROM 0x080E500E: `00-00` faces right -> `set_flip(me.alliance)`!
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0x31, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            ;(me.state :: GtsProjState).stage = 0
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.breaking, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                if c.hit_flags ~= 0 then
                    battle.effect(me.pos, FX.blast)
                    battle.play_sound(SFX.blast)
                    battle.shake_camera(1, 15)
                end
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GtsProjState
            if s.stage == 0 then
                c:set_region(nil)
                if me.sprite.steps >= 14 then
                    s.stage = 1
                    me.anim, me.anim_loaded = 0x32, 0xFF
                    battle.play_sound(SFX.burst) -- ROM 0x080E50E2: 0x94
                    c:set_region(regions.single)
                end
                c:present()
                me:update_sprite_while_dimmed()
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0A_0000), p.y, p.z) -- 10 px/t
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local GTSSHOOT_KIND = new.kind {
    id = "pa/gtsshoot-controller",
    pool = "effect",
    update = navi_helpers.navi_phases {
        name = "GtsShoot",
        no_anti_navi = true,
        user_stays = true,
        plain_show_user = true,
        post_wait = 15,
        check_spawn = function(me: Object): boolean
            return navi_helpers.panel_free_of_opp_actors(me.panel_x, me.panel_y, me.alliance)
                and field.solid(me.panel_x, me.panel_y)
        end,
        appear = function(me: Object): boolean
            if me.phase_init == 0 then
                navi_helpers.begin_navi(me, SPR.gutsman, 4, false, true, false, 0, true)
                me.pos = Vec3.new(int.i32(me.pos.x - me.facing * 0x08_0000), int.i32(me.pos.y - 0x02_0000), 0)
                me.timer = 0
                me.phase_init = 4
            elseif me.timer == 7 then
                navi_helpers.set_navi_anim(me, 0)
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 37 then
                if not field.solid(me.panel_x, me.panel_y) then
                    navi_helpers.end_navi(me)
                    return false
                end
                return true
            end
            return false
        end,
        effect = function(me: Object)
            if me.phase_init == 0 then
                local user = me.related1 or battle.player(me.alliance)
                if user then
                    dimming.hide_user(user)
                end
                navi_helpers.set_navi_anim(me, 7)
                -- ROM 0x080C87E0: spawns projectile on MegaMan/GutsMan's own panel (anim 0x31 winds up in hand).
                if field.valid(me.panel_x, me.panel_y) then
                    local proj = battle.spawn(GTSSHOOT_PROJ_KIND)
                    if proj then
                        proj.panel_x, proj.panel_y = me.panel_x, me.panel_y
                        proj.alliance, proj.flip = me.alliance, me.flip
                        proj.run_while_dimmed = true
                        proj:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    end
                end
                me.timer = 0
                me.phase_init = 4
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 97 then
                navi_helpers.end_navi(me)
            end
        end,
        leave = function(me: Object): boolean
            if me.phase_init == 0 then
                if me.visible then
                    navi_helpers.set_navi_anim(me, 3)
                end
                me.timer = 0
                me.phase_init = 4
            elseif me.timer == 5 then
                me.visible = false
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
            me.timer += 1
            return me.timer >= 20
        end,
    },
}

-- =============================================================================
-- 23. MomQuake (0x15D, `0x080FDFD4` -> AttackObj 0xAF `0x080ED1E0`):
--     Registers in owner obstacle slot (`0x080FE044`), undims after 30t, runs 480 non-dimmed
--     ticks dropping 19 falling `200 + bonus` breaking boulders (`10-35`, NO panel cracking,
--     SFX `0xD8` every 32t, `shake_camera(2, 25)` every 25t, SFX `0x95` on land)!
-- =============================================================================
local MOMQUAKE_BOULDER_KIND = new.kind {
    id = "pa/momquake-boulder",
    pool = "attack",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.boulder)
            sp.shadow = "ground"
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0xB0_0000)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            local nz = math.max(0, int.i32(p.z - 0x0C_0000))
            me.pos = Vec3.new(p.x, p.y, nz)
            if nz == 0 then
                if field.solid(me.panel_x, me.panel_y) then
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0x10_0000,
                        region = regions.single,
                        hit_effect = sparks.breaking,
                        target = collision.hits_navis,
                        self_type = collision.breaking,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.effect(me.pos, FX.ground_crack)
                    battle.play_sound(SFX.boulder_land)
                else
                    battle.effect(me.pos, FX.puff)
                end
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type QuakeState = { tick: number }

local MOMQUAKE_SPAWNER_KIND = new.kind {
    id = "pa/momquake-spawner",
    pool = "effect",
    state = { tick = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.hp, me.max_hp = 1, 1
            local s = me.state :: QuakeState
            s.tick = 0
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() or me.hp == 0 then
                obstacle.unregister(me)
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: QuakeState
            if s.tick % 32 == 0 then
                battle.play_sound(SFX.quake)
            end
            if s.tick % 25 == 0 then
                battle.shake_camera(2, 25)
                local rx, ry = navi_helpers.random_enemy_panel(me.alliance, false)
                if rx and ry then
                    local b = battle.spawn(MOMQUAKE_BOULDER_KIND)
                    if b then
                        b.panel_x, b.panel_y = rx, ry
                        b.alliance, b.flip = me.alliance, me.flip
                        b:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    end
                end
            end
            s.tick += 1
            if s.tick >= 480 then
                obstacle.unregister(me)
                me:set_lifecycle("destroy")
            end
        else
            me:destroy()
        end
    end,
}

local MOMQUAKE_KIND = new.kind {
    id = "pa/momquake-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "MomQuake",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local sp = battle.spawn(MOMQUAKE_SPAWNER_KIND)
                if sp then
                    sp.alliance, sp.flip = me.alliance, me.flip
                    sp:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    obstacle.register(sp, me.alliance, 1)
                end
                me.timer = 30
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
-- 24. PrixPowr (0x15E, `0x080FDF3C` -> `0x080D4BB0..0x080D4D24` -> AttackObj 0xAE `0x080ED04C`):
--     AntiNavi-checkable! Summons BowlMan (`08-0E`), checks `field.solid` after 38t fade-in,
--     winds up 62t (`12t` anim 3 + `50t`), then rolls 6x `300 + bonus` breaking bowling balls
--     (`10-44` anim 1, `shadow="with_sprite"`, `flip=alliance^1`, 5 px/t, SFX `0xE0`) 14t apart
--     across relative rows `{0, -1, +1, 0, -1, +1}` from `me.panel_y` (`0x080D4CF0`)!
-- =============================================================================
local PRIXPOWR_BALL_KIND = new.kind {
    id = "pa/prixpowr-ball",
    pool = "attack",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.bowl_ball)
            sp.shadow = "with_sprite" -- ROM 0x080ED08A: 0x08002DB8!
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.breaking, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                if c.hit_flags ~= 0 then
                    battle.effect(me.pos, FX.impact)
                end
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x05_0000), p.y, p.z) -- 5 px/t
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type CountState = { hits: number }
-- ROM 0x080D4CF0: signed byte offsets `{0, -1, +1}` relative to `me.panel_y`, repeated twice.
local PRIX_ROW_OFFSETS: { number } = { 0, -1, 1, 0, -1, 1 }

local PRIXPOWR_APPEAR = navi_helpers.appear_alpha(SPR.bowlman, false)

local PRIXPOWR_KIND = new.kind {
    id = "pa/prixpowr-controller",
    pool = "effect",
    state = { hits = "u8" },
    update = navi_helpers.navi_phases {
        name = "PrixPowr",
        appear = function(me: Object): boolean
            local done = PRIXPOWR_APPEAR(me)
            if done and not field.solid(me.panel_x, me.panel_y) then
                navi_helpers.end_navi(me)
                return false
            end
            return done
        end,
        effect = function(me: Object)
            local s = me.state :: CountState
            if me.phase_init == 0 then
                navi_helpers.set_navi_anim(me, 3)
                me.timer = 0
                s.hits = 0
                me.phase_init = 4
            end
            if me.timer == 62 then
                navi_helpers.set_navi_anim(me, 5)
            end
            if me.timer >= 62 and (me.timer - 62) % 14 == 0 and s.hits < 6 then
                s.hits += 1
                local row = me.panel_y + PRIX_ROW_OFFSETS[s.hits]
                local sx = me.panel_x + me.facing
                battle.play_sound(SFX.bass_burst) -- ROM 0x080D4CCE: plays 0xE0 on each roll!
                if row >= 1 and row <= 3 and field.valid(sx, row) then
                    local b = battle.spawn(PRIXPOWR_BALL_KIND)
                    if b then
                        b.panel_x, b.panel_y = sx, row
                        b.alliance, b.flip = me.alliance, me.flip
                        b.run_while_dimmed = true
                        b:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    end
                end
            elseif me.timer == 62 + 6 * 14 then
                navi_helpers.set_navi_anim(me, 0)
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if s.hits >= 6 and me.timer >= 62 + 6 * 14 + 10 then
                navi_helpers.end_navi(me)
            end
        end,
        leave = navi_helpers.leave_alpha(24, 0),
    },
}

-- =============================================================================
-- 25. MstrStyl (0x15F, `0x080FE0A0` -> ActorObj 0x66 `0x080D5620..0x080D5890`):
--     NO AntiNavi; checks `panel_free_of_opp_actors` (`0x080FE158`).
--     70t 3-clone Style split (`0x109`) -> 8 Style-clone strikes (`30t` apart, `100 + bonus` Null,
--     `hit_mod=3`, SFX `0xC5`) -> 60t Style-cycling charge (`anim 0x3A`, SFX `0xB5`) ->
--     9th full-enemy-area `piercing_break` finisher (`SFX 0xE6`, `shake_camera(3, 90)`)!
-- =============================================================================
type OrbitCloneState = { idx: number, tick: number, cx: number, cy: number }
local ORBIT_PALS: { number } = { 3, 6, 9 }
local ORBIT_ANIMS: { number } = { 2, 3, 1 }
local ORBIT_DIRS_X: { number } = { -1, 1, 0 }
local ORBIT_DIRS_Y: { number } = { -1, -1, 1 }

local MSTRSTYL_ORBIT_KIND = new.kind {
    id = "pa/mstrstyl-orbit-clone",
    pool = "effect",
    state = { idx = "u8", tick = "u8", cx = "i32", cy = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local s = me.state :: OrbitCloneState
            local idx = math.clamp(s.idx, 1, 3)
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.megaman)
            sp.shadow = "ground"
            sp.palette = ORBIT_PALS[idx]
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = ORBIT_ANIMS[idx], 0xFF
            me:set_coordinates_from_panel()
            s.cx, s.cy = me.pos.x, me.pos.y
            s.tick = 0
            me.pos = Vec3.new(s.cx, s.cy, 0)
            sp.color_shader = 31 * 0x0421
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: OrbitCloneState
            s.tick += 1
            local idx = math.clamp(s.idx, 1, 3)
            if s.tick == 30 and idx == 1 then
                battle.play_sound(SFX.fade)
            end
            if s.tick > 30 and s.tick <= 61 then
                local dt = s.tick - 30
                local lvl = math.clamp(31 - dt, 0, 31)
                me.sprite.color_shader = lvl * 0x0421
                local dx = ORBIT_DIRS_X[idx] * me.facing * dt * 0x01_4000
                local dy = ORBIT_DIRS_Y[idx] * dt * 0x00_C000
                me.pos = Vec3.new(int.i32(s.cx + dx), int.i32(s.cy + dy), 0)
            elseif s.tick > 91 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:free()
        end
    end,
}

local MSTRSTYL_KIND = new.kind {
    id = "pa/mstrstyl-controller",
    pool = "effect",
    state = { hits = "u8" },
    update = navi_helpers.navi_phases {
        name = "MstrStyl",
        no_anti_navi = true,
        user_stays = true,
        post_wait = 15,
        check_spawn = function(me: Object): boolean
            return navi_helpers.panel_free_of_opp_actors(me.panel_x, me.panel_y, me.alliance)
        end,
        appear = function(me: Object): boolean
            if me.phase_init == 0 then
                local user = me.related1 or battle.player(me.alliance)
                if user then
                    dimming.hide_user(user)
                end
                navi_helpers.begin_navi(me, SPR.megaman, 0, true, true, true)
                me.visible = false
                for i = 1, 3 do
                    local c = battle.spawn(MSTRSTYL_ORBIT_KIND)
                    if c then
                        c.panel_x, c.panel_y = me.panel_x, me.panel_y
                        c.alliance, c.flip = me.alliance, me.flip
                        c.run_while_dimmed = true
                        ;(c.state :: OrbitCloneState).idx = i
                    end
                end
                battle.play_sound(SFX.antiswrd) -- ROM 0x080D56D8: 0x109
                me.timer = 0
                me.phase_init = 4
            end
            me.timer += 1
            return me.timer >= 70
        end,
        effect = function(me: Object)
            local s = me.state :: CountState
            if me.phase_init == 0 then
                me.timer = 0
                s.hits = 0
                me.phase_init = 4
            end
            if me.timer % 30 == 0 and s.hits < 8 then
                s.hits += 1
                local tx, ty = enemy_target(me.alliance)
                local is_sword = (s.hits % 4) == 3
                local reg = if is_sword then regions.wide else regions.single
                battle.palette_flash(1, 4, true, true)
                battle.play_sound(SFX.flash) -- ROM 0x080D5712: 0xC5
                dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = 0, -- ROM: ALL 8 Style-clone hits are Null element!
                    z = 0x10_0000,
                    region = reg,
                    hit_effect = if is_sword then sparks.heavy else sparks.breaking,
                    target = collision.hits_navis,
                    self_type = if is_sword then collision.slash_break else collision.breaking,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(tx, ty, reg, me.alliance, if is_sword then FX.wide_slash else FX.impact, 0x10_0000)
            elseif me.timer == 240 then
                -- ROM 0x080D577A: show MegaMan in anim 0x3A, charge glow at z=60px, SFX 0xB5, 60t palette cycle!
                me.visible = true
                navi_helpers.set_navi_anim(me, 0x3A)
                me.sprite.palette = 12
                local fx = battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x3C_0000), FX.charge_glow)
                if fx then
                    fx.run_while_dimmed = true
                end
                battle.play_sound(SFX.charge)
            elseif me.timer > 240 and me.timer < 300 then
                local step = (me.timer - 240) // 4
                me.sprite.palette = (12 - (step % 5) * 3)
            elseif me.timer == 300 then
                -- ROM 0x080D57CC..0x080D5826: restore player palette + 9th full-field piercing+breaking finisher!
                local user = me.related1 or battle.player(me.alliance)
                if user then
                    looks.copy(me.sprite, user.sprite, "palette")
                else
                    me.sprite.palette = 0
                end
                local region = regions.other_area[me.alliance]
                dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = region,
                    hit_effect = sparks.blast,
                    target = collision.hits_navis,
                    self_type = collision.piercing_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(me.panel_x, me.panel_y, region, me.alliance, FX.blast, 0x10_0000)
                battle.palette_flash(1, 32, true, true)
                battle.play_sound(SFX.mstrstyl_finish)
                battle.shake_camera(3, 90)
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
            me.timer += 1
            if me.timer >= 390 then
                navi_helpers.abort_navi(me)
            end
        end,
    },
}

-- =============================================================================
-- 26. BassGS (0x138, `0x080FD918` -> `0x080D2D9E..0x080D2E50` -> `0x080EA0C6..0x080EA5B6`):
--     Vanishing World (NO DarkHole check; DOES check `user_panel_solid` at `0x080D2D9E`!):
--     Warps MegaMan out, summons Bass (`08-12`, 49t blue shader + alpha fade-in) + `Eff[0x26]` cloak overlay,
--     spawns `10-54` (`bass-vanish`: `anim 0` 31t + `SFX 0x93` -> `anim 1` 20t -> spawns `10-55` & holds `anim 2` 120t -> `anim 3` 17t),
--     spawns `10-55` (`bass-vanish-beam` at `bass_cx + facing*86px`): white/`anim 0` -> at `t=15` clears white + `anim 1` +
--     `SFX 0xD3` + palette flash + 8-panel diamond `THROWN_PIERCING_BREAK` (ROM row `0x22`), -> at `t=30` `anim 2`, hides at `t=38`!
-- =============================================================================
type BassBeamState = { tick: number, origin_x: number, origin_y: number }

local BASSGS_BEAM_KIND = new.kind {
    id = "pa/bassgs-beam",
    pool = "effect",
    state = { tick = "u8", origin_x = "u8", origin_y = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.bass_vanish_beam) -- `10-55`
            sp.shadow = "with_sprite"
            sp.white = true
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            ;(me.state :: BassBeamState).tick = 0
            battle.play_sound(SFX.vanish) -- SFX `0xD3`
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: BassBeamState
            s.tick += 1
            if s.tick == 15 then
                me.sprite.white = false
                me.anim, me.anim_loaded = 1, 0xFF
                dim_hitbox(me, {
                    panel_x = s.origin_x,
                    panel_y = s.origin_y,
                    element = 0,
                    z = 0,
                    region = VANISHING_WORLD_REGION,
                    hit_effect = sparks.plain,
                    target = collision.hits_navis,
                    self_type = navi_helpers.THROWN_PIERCING_BREAK, -- ROM `col 0x22/0x23`: Invis-piercing + Breaking + Mole!
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.palette_flash(1, 2, true, true)
            elseif s.tick == 30 then
                me.anim, me.anim_loaded = 2, 0xFF
            elseif s.tick >= 38 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:free()
        end
    end,
}

type BassOrbState = { tick: number, origin_x: number, origin_y: number }

local BASSGS_ORB_KIND = new.kind {
    id = "pa/bassgs-orb",
    pool = "effect",
    state = { tick = "u8", origin_x = "u8", origin_y = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.bass_vanish) -- `10-54`
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            ;(me.state :: BassOrbState).tick = 0
            battle.play_sound(SFX.fade) -- SFX `0x93`
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: BassOrbState
            s.tick += 1
            if s.tick == 31 then
                me.anim, me.anim_loaded = 1, 0xFF
            elseif s.tick == 51 then
                me.anim, me.anim_loaded = 2, 0xFF
                local ocx, ocy = field.center(s.origin_x, s.origin_y)
                local dir = if me.alliance == 0 then 1 else -1
                local bx = int.i32(ocx + dir * 0x56_0000)
                local beam = battle.spawn(BASSGS_BEAM_KIND, Vec3.new(bx, ocy, 0))
                if beam then
                    beam.panel_x, beam.panel_y = s.origin_x, s.origin_y
                    beam.alliance, beam.flip = me.alliance, me.flip
                    beam.run_while_dimmed = true
                    beam:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    local bs = beam.state :: BassBeamState
                    bs.origin_x, bs.origin_y = s.origin_x, s.origin_y
                end
            elseif s.tick == 171 then
                me.anim, me.anim_loaded = 3, 0xFF
            elseif s.tick >= 188 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:free()
        end
    end,
}

type BassGsState = { panels: { number }, count: number, idx: number, orb: Object? }

local BASSGS_KIND = new.kind {
    id = "pa/bassgs-controller",
    pool = "effect",
    state = { panels = "u8[8]", count = "u8", idx = "u8", orb = "object" },
    update = navi_helpers.navi_phases {
        name = "BassGS",
        appear = navi_helpers.appear_shader(SPR.bass, 10, 6, 11, 32, function(me: Object, t: number)
            if t == 0 then
                navi_helpers.spawn_synced_overlay(me, SPR.bass, 14, { flip = bit32.bxor(me.alliance, 1) })
            end
        end, false),
        effect = function(me: Object)
            local s = me.state :: BassGsState
            if me.phase_init == 0 then
                -- ROM `A6BE 0x080D2D9E`: hole check after fade-in -> jump straight to `LEAVE` on hole!
                if not navi_helpers.user_panel_solid(me) then
                    navi_helpers.end_navi(me)
                    return
                end
                navi_helpers.set_navi_anim(me, 0x0D)
                s.count = 0
                s.idx = 0
                s.orb = nil
                local bx = me.panel_x + me.facing
                if bx >= 1 and bx <= 6 then
                    local orb = battle.spawn(BASSGS_ORB_KIND)
                    if orb then
                        orb.panel_x, orb.panel_y = bx, me.panel_y
                        orb.alliance, orb.flip = me.alliance, me.flip
                        orb.run_while_dimmed = true
                        orb:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        local os = orb.state :: BassOrbState
                        os.origin_x, os.origin_y = me.panel_x, me.panel_y
                        s.orb = orb
                    end
                end
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 81 then
                -- `51t` orb charge + `30t` beam expand (`t=81`): SFX `0xED` + crack all non-hole panels in diamond!
                battle.play_sound(SFX.bonus)
                battle.shake_camera(3, 60)
                local n = 0
                for _, off in VANISHING_WORLD_OFFSETS do
                    local px = me.panel_x + off[1] * me.facing
                    local py = me.panel_y + off[2]
                    if px >= 1 and px <= 6 and py >= 1 and py <= 3 and field.valid(px, py) and field.solid(px, py) then
                        field.crack(px, py)
                        n += 1
                        s.panels[n] = bit32.bor(px, bit32.lshift(py, 4))
                    end
                end
                s.count = n
                s.idx = 0
            end
            if me.timer >= 81 and me.timer < 141 and (me.timer - 81) % 5 == 0 and s.count > 0 then
                s.idx = (s.idx % s.count) + 1
                local packed = s.panels[s.idx]
                local px, py = bit32.band(packed, 7), bit32.rshift(packed, 4)
                local cx, cy = field.center(px, py)
                local fx = battle.effect(Vec3.new(cx, cy, 0), FX.blast)
                if fx then
                    fx.run_while_dimmed = true
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            local orb = s.orb
            if me.timer >= 188 and (orb == nil or not orb.active) then
                navi_helpers.end_navi(me)
            end
        end,
        leave = navi_helpers.leave_shader_alpha(10, 11),
    },
}

local chips: { [string]: Chip } = {
    ["z-canon1"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 0, code_run = { chip = cannons.cannon, count = 3 } },
        },
        action = make_zeta_action("z-canon1/action", nil, 1),
    },
    ["z-canon2"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 60,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 1, code_run = { chip = cannons.hicannon, count = 3 } },
        },
        action = make_zeta_action("z-canon2/action", nil, 2),
    },
    ["z-canon3"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 80,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 2, code_run = { chip = cannons["m-cannon"], count = 3 } },
        },
        action = make_zeta_action("z-canon3/action", nil, 3),
    },
    ["z-punch"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 80,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 32, code_run = { chip = punches.gutpunch, count = 3 } },
        },
        action = make_zeta_action("z-punch/action", punches.gutpunch, 0),
    },
    ["z-strght"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 33, code_run = { chip = punches.gutstrgt, count = 3 } },
        },
        action = make_zeta_action("z-strght/action", punches.gutstrgt, 0),
    },
    ["z-impact"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 160,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 34, code_run = { chip = punches.gutimpct, count = 3 } },
        },
        action = make_zeta_action("z-impact/action", punches.gutimpct, 0),
    },
    ["z-varibl"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 160,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 3, code_run = { chip = blades.varswrd, count = 3 } },
        },
        action = make_zeta_action("z-varibl/action", blades.varswrd, 0),
    },
    ["z-yoyo1"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 35, code_run = { chip = yoyos["yo-yo1"], count = 3 } },
        },
        action = make_zeta_action("z-yoyo1/action", yoyos["yo-yo1"], 0),
    },
    ["z-yoyo2"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 50,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 36, code_run = { chip = yoyos["yo-yo2"], count = 3 } },
        },
        action = make_zeta_action("z-yoyo2/action", yoyos["yo-yo2"], 0),
    },
    ["z-yoyo3"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 60,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 37, code_run = { chip = yoyos["yo-yo3"], count = 3 } },
        },
        action = make_zeta_action("z-yoyo3/action", yoyos["yo-yo3"], 0),
    },
    ["z-step1"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 130,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 4, code_run = { chip = blades.stepswrd, count = 3 } },
        },
        action = make_zeta_action("z-step1/action", blades.stepswrd, 0),
    },
    ["z-step2"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 130,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 5, code_run = { chip = blades.stepcros, count = 3 } },
        },
        action = make_zeta_action("z-step2/action", blades.stepcros, 0),
    },
    timebom = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 500,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 38, code_run = { chip = traps.timebomb, count = 3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(TIMEBOM_CTRL, user, spec)
        end,
    },
    ["h-burst"] = {
        action = HBURST_ACTION,
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 15,
        flags = { "has_damage" },
        program_advances = {
            { order = 6, code_run = { chip = spreaders.spreader, count = 3 } },
        },
    },
    bubsprd = {
        codes = PA_CODES,
        element = "aqua",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 300,
        hit_param = 0,
        lockout = 15,
        flags = { "has_damage" },
        program_advances = {
            { order = 7, sequence = { spreaders.bubbler, spreaders["bub-v"], spreaders.bublside } },
            { order = 52, code_run = { chip = spreaders.bubbler, count = 3 } },
            { order = 53, code_run = { chip = spreaders["bub-v"], count = 3 } },
            { order = 54, code_run = { chip = spreaders.bublside, count = 3 } },
        },
        action = spreader_lib.action { id = "bubsprd/action", delay = 1, z = 0x00, shot = BUB_BURST },
    },
    heatsprd = {
        codes = PA_CODES,
        element = "fire",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 300,
        hit_param = 0,
        lockout = 15,
        flags = { "has_damage" },
        program_advances = {
            { order = 8, sequence = { spreaders.heatshot, spreaders["heat-v"], spreaders.heatside } },
            { order = 55, code_run = { chip = spreaders.heatshot, count = 3 } },
            { order = 56, code_run = { chip = spreaders["heat-v"], count = 3 } },
            { order = 57, code_run = { chip = spreaders.heatside, count = 3 } },
        },
        action = spreader_lib.action { id = "heatsprd/action", delay = 1, z = 0x00, shot = HEAT_BURST },
    },
    lifeswrd = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 400,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 9, sequence = { blades.sword, blades.wideswrd, blades.longswrd } },
        },
        action = swords.slash {
            id = "lifeswrd/action",
            blade = swords.blade,
            hit = { region = regions.wide_long, collision = SWORD_HIT, hit_mod = 3 },
            effect = FX.big_slash,
            sound = swords.big_swing,
        },
    },
    elemswrd = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 150,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 10, sequence = { blades.fireswrd, blades.aquaswrd, blades.elecswrd, blades.bambswrd } },
        },
        action = ELEMSWRD_ACTION,
    },
    evilcut = {
        action = EVILCUT_ACTION,
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 150,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 11, sequence = { blades.stepswrd, blades.heroswrd, blades.stepcros } },
        },
    },
    ["2xhero"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 70,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 12, sequence = { blades.slasher, blades.custswrd, blades.varswrd, navis.protoman } },
            { order = 13, sequence = { blades.slasher, blades.custswrd, blades.varswrd, navis.protomnv2 } },
            { order = 14, sequence = { blades.slasher, blades.custswrd, blades.varswrd, navis.protomnv3 } },
            { order = 15, sequence = { blades.slasher, blades.custswrd, blades.varswrd, navis.protomnv4 } },
        },
        dimming = hero_combo_hook(10),
    },
    hyperrat = {
        action = HYPERRAT_ACTION,
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 500,
        hit_param = 0,
        lockout = 10,
        flags = { "has_damage" },
        program_advances = {
            { order = 39, sequence = { magnums.ratton1, magnums.ratton2, magnums.ratton3 } },
        },
    },
    evercrse = {
        action = EVERCRSE_ACTION,
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 40, sequence = { require("./crsshld").crsshld1, require("./crsshld").crsshld2, require("./crsshld").crsshld3 } },
        },
    },
    gelrain = {
        codes = PA_CODES,
        element = "aqua",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 150,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            -- ROM 0x0800D680[48..50]: code-runs ONLY (no MetaGel1+2+3 sequence recipe!).
            { order = 20, code_run = { chip = metagels.metagel1, count = 3 } },
            { order = 21, code_run = { chip = metagels.metagel2, count = 3 } },
            { order = 22, code_run = { chip = metagels.metagel3, count = 3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(GELRAIN_KIND, user, spec, true)
        end,
    },
    poisphar = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming" },
        program_advances = {
            { order = 24, sequence = { poisons.poismask, poisons.poisface, poisons.anubis } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(POISPHAR_CTRL, user, spec)
        end,
    },
    bodygrd = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 25, sequence = { antis.antidmg, antis.antinavi, blades.muramasa } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(BODYGRD_CTRL, user, spec, true)
        end,
    },
    ["500barr"] = {
        action = barriers.action("pa/500barr-action", barriers.barrier_500),
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = {},
        program_advances = {
            { order = 26, sequence = { barrier_chips.barrier, barrier_chips.barr100, barrier_chips.barr200 } },
        },
    },
    bigheart = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 50,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 27, sequence = { stages.holypanl, recovs.recov300, navis.roll } },
            { order = 28, sequence = { stages.holypanl, recovs.recov300, navis.rollv2 } },
            { order = 29, sequence = { stages.holypanl, recovs.recov300, navis.rollv3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(BIGHEART_KIND, user, spec, true)
        end,
    },
    gtsshoot = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 300,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 41, sequence = { traps.guard, punches.dashatk, navis.gutsman } },
            { order = 42, sequence = { traps.guard, punches.dashatk, navis.gutsmanv2 } },
            { order = 43, sequence = { traps.guard, punches.dashatk, navis.gutsmanv3 } },
            { order = 44, sequence = { traps.guard, punches.dashatk, navis.gutsmanv4 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(GTSSHOOT_KIND, user, spec)
        end,
    },
    deuxhero = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 70,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 16, sequence = { blades.custswrd, blades.varswrd, navis.protoman } },
            { order = 17, sequence = { blades.custswrd, blades.varswrd, navis.protomnv2 } },
            { order = 18, sequence = { blades.custswrd, blades.varswrd, navis.protomnv3 } },
            { order = 19, sequence = { blades.custswrd, blades.varswrd, navis.protomnv4 } },
        },
        dimming = hero_combo_hook(7), -- ROM 0x080CF774[0] = 7 hits (490 total)!
    },
    momquake = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 200,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 30, sequence = { rockcubes.rockcube, rockcubes.rockcube, mega.godstone } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(MOMQUAKE_KIND, user, spec, true)
        end,
    },
    prixpowr = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 300,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            -- ROM 0x0800D57C[15..17]: ONLY V5 Navis (KingManV5 / MistManV5 / BowlManV5)!
            { order = 49, sequence = { utilities.team1, utilities.team2, navis.kingmanv5 } },
            { order = 50, sequence = { utilities.team1, utilities.team2, navis.mistmanv5 } },
            { order = 51, sequence = { utilities.team1, utilities.team2, navis.bowlmanv5 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(PRIXPOWR_KIND, user, spec, true)
        end,
    },
    mstrstyl = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 31, sequence = { mega.salamndr, mega.fountain, mega.bolt, mega.gaiablad } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(MSTRSTYL_KIND, user, spec, true)
        end,
    },
    bassgs = {
        codes = { "X" },
        element = "null",
        family = "break",
        class = "giga",
        rarity = 4,
        mb = 99,
        damage = 700,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "navi", "library" },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(BASSGS_KIND, user, spec, true)
        end,
    },
}

return chips
