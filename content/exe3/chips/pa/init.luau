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
local crsshld_bite = require("../objects/crsshld_bite")
local dimming_chips = require("@exelib/dimming")
local hitbox = require("../lib/hitbox")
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
local spreaders = require("./spreader")
local stages = require("./stage")
local swords = require("../lib/swords")
local traps = require("./trap")
local utilities = require("./utility")
local yoyos = require("./yoyo")
local zeta = require("../lib/zeta")

local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x0F880080
local SWORD_HIT = { hits = collision.hits_navis, is = collision.slash }
local PA_CODES = { "A", "B", "C", "D", "E", "*" }

local SPR = {
    megaman = asset.sprite("megaman"), -- 00-00
    gutsman = asset.sprite("gutsman"), -- 08-08
    protoman = asset.sprite("protoman"), -- 08-09
    bowlman = asset.sprite("bowlman"), -- 08-0E
    bass = asset.sprite("bass"), -- 08-12
    roll = asset.sprite("roll"), -- 10-14
    shield = asset.sprite("reflector-shield"), -- 0c-03
    sword_slash = asset.sprite("sword-slash"), -- 0c-0c
    big_slash = asset.sprite("big-slash"), -- 0c-0d
    hyper_rat = asset.sprite("hyper-rat"), -- 0c-1f
    cross_slash = asset.sprite("nobeam"), -- 0c-35
    timebom_plus = asset.sprite("fan-alt"), -- 0c-39
    metagel = asset.sprite("metagel-obj"), -- 04-1c
    boulder = asset.sprite("drill-boulder"), -- 10-35
    bowl_ball = asset.sprite("mistman"), -- 10-44
    bass_vanish = asset.sprite("bass-vanish"), -- 10-54
    shield_look = attachment.look { sprite = asset.sprite("reflector-shield"), palette = 0 },
}

local FX = {
    big_slash = new.effect { sprite = SPR.big_slash, anim = 0, palette = 0, steps = 15 },
    wide_slash = new.effect { sprite = SPR.sword_slash, anim = 0, palette = 0, steps = 12 },
    hero_slash = new.effect { sprite = SPR.sword_slash, anim = 4, palette = 2, steps = 12 },
    cross_slash = new.effect { sprite = SPR.cross_slash, anim = 0, palette = 0, steps = 15 },
    blast = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 18 },
    impact = new.effect { sprite = asset.sprite("impact"), anim = 0, palette = 0, steps = 18 },
    flash = new.effect { sprite = asset.sprite("pink-flash"), anim = 1, palette = 0, steps = 10 },
    puff = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 12 },
    heat_blast = new.effect { sprite = asset.sprite("heat-blast"), anim = 0, palette = 0, steps = 30 },
    bubble_splash = new.effect { sprite = asset.sprite("bubble-splash"), anim = 0, palette = 0, steps = 26 },
    ground_crack = new.effect { sprite = asset.sprite("ground-crack"), anim = 0, palette = 0, steps = 20 },
    vanish = new.effect { sprite = SPR.bass_vanish, anim = 0, palette = 0, steps = 24 },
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
    quake = asset.sound("quake"), -- 0xD8
    metagel_fall = asset.sound("metagel-fall"), -- 0xDA
    bass_burst = asset.sound("bass-burst"), -- 0xE0
    mstrstyl_finish = asset.sound("mstrstyl-finish"), -- 0xE6
    bonus = asset.sound("damage-bonus"), -- 0xED
    antiswrd = asset.sound("antiswrd-counter"), -- 0x109
}

local VANISHING_WORLD_REGION = new.region {
    panels = {
        { 1, 0 },
        { 2, -1 },
        { 2, 0 },
        { 2, 1 },
        { 3, -1 },
        { 3, 0 },
        { 3, 1 },
        { 4, 0 },
    },
}

local function dim_hitbox(owner: Object, spec: HitboxSpec)
    hitbox.dim(owner, spec)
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
            if p and p.alliance == opp_side and field.check(x, y, SOLID_PANEL, OCCUPIED_PANEL) then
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
-- 6. TimeBom+ (`timebom`, 0x14C): 200-HP destructible obstacle (`0c-39`) on random valid
--    enemy panel; 210t countdown (0x8A x3 + 0x8B); normal attack (`collision.attack`,
--    `hit_mod=3`, SFX `0xED`) across entire enemy area!
-- =============================================================================
type TimeBomPlusState = { ticks: number }

local function timebom_plus_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    battle.effect(me.pos, FX.puff)
    if me.hp == 0 then
        battle.play_sound(SFX.blast)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local TIMEBOM_PLUS_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = timebom_plus_destroy,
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
        local s = me.state :: TimeBomPlusState
        s.ticks -= 1
        if s.ticks == 150 or s.ticks == 90 then
            battle.play_sound(SFX.timebomb_tick)
        elseif s.ticks == 30 then
            me.anim, me.anim_loaded = 1, 0xFF
            battle.play_sound(SFX.timebomb_last)
        elseif s.ticks <= 0 then
            local area = regions.other_area[me.alliance]
            hitbox.spawn(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 0,
                z = 0x10_0000,
                region = area,
                hit_effect = sparks.blast,
                target = collision.hits_navis,
                self_type = collision.attack,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 3,
            })
            battle.region_effects(me.panel_x, me.panel_y, area, me.alliance, FX.blast, 0x10_0000)
            battle.play_sound(SFX.bonus)
            battle.shake_camera(1, 60)
            me:set_action(2)
        end
    end,
}

local TIMEBOM_OBJ = new.kind {
    id = "pa/timebom-plus-bomb",
    pool = "attack",
    state = { ticks = "u16" },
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
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 200, 200 -- ROM 0x080F9BEC[1] = 200 HP!
            me.timer = 6000
            ;(me.state :: TimeBomPlusState).ticks = 210
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            battle.play_sound(SFX.appear)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me)
            me:hit_spark()
            obstacle.tick_lifetime(me)
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = TIMEBOM_PLUS_ACTIONS[a]
                if fn then
                    fn(me)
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
-- 7. H-Burst (0x14D): Non-dimming row shot (1 panel/t, SFX 0x7D) -> on hitting a target,
--    triggers 5 alternating `regions.plus`/`regions.x` 100-dmg blasts (8t apart, `hit_mod=0`)!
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
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.blast)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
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
                    s.blasts = 0
                    s.tick = 1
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
                    battle.region_effects(me.panel_x, me.panel_y, reg, me.alliance, FX.flash, 0x10_0000)
                    battle.play_sound(SFX.spreader)
                    if s.blasts >= 5 then
                        me:set_lifecycle("destroy")
                        return
                    end
                    s.tick = 8
                end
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
            me.step_init = 4
        end
        if s.timer == 2 then
            battle.play_sound(SFX.spreader)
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
        s.timer += 1
        if s.timer >= 18 then
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 8 & 9. BubSprd (0x14E) & HeatSprd (0x14F): Non-dimming 300-dmg 3x3 (`hit_mod=0`,
--        launch SFX 0x7D, impact SFX 0xAE/0xA9, plus 3 ROM code-run recipes each)!
-- =============================================================================
local HEAT_BURST = bullet.variant { region = regions.square, hit_mod = 0, effect = FX.heat_blast, sound = SFX.heat_blast }
local BUB_BURST = bullet.variant { region = regions.square, hit_mod = 0, effect = FX.bubble_splash, sound = SFX.freeze }

local function make_big_spreader(id: string, elem: number, burst: BulletVariant): Action
    return new.action {
        id = id,
        state = { timer = "u16", hits = "u8" },
        update = function(me: Object, s: PaActState)
            if me.step_init == 0 then
                me:set_animation(anims.buster_shoot(me))
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
            end
            if s.timer == 2 then
                local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                battle.play_sound(SFX.spreader)
                bullet.fire(me, me.panel_x + me.facing, me.panel_y, 0x10_0000, burst, elem, dmg)
            end
            s.timer += 1
            if s.timer >= 18 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 11. ElemSwrd (0x151): 4x 1x3 `regions.wide` slashes (Fire->Aqua->Elec->Wood,
--     150 each, `hit_mod=0`, blades `0c-08..0b`, slash `0c-0c`, SFX `0x75`)!
-- =============================================================================
local ELEM_IDS = { 1, 2, 3, 4 }
local ELEM_SPARKS = { sparks.fire, sparks.aqua, sparks.elec, sparks.wood }
local ELEM_BLADES = { swords.fire_blade, swords.aqua_blade, swords.elec_blade, swords.wood_blade }

local ELEMSWRD_ACTION = new.action {
    id = "elemswrd/action",
    state = { timer = "u16", hits = "u8" },
    update = function(me: Object, s: PaActState)
        if me.step_init == 0 then
            me.anim = anims.SWORD_SWING
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, ELEM_BLADES[1], "related", 0)
            s.timer = 0
            s.hits = 0
            me.step_init = 4
        end
        if s.timer % 12 == 2 and s.hits < 4 then
            s.hits += 1
            local idx = s.hits
            me:set_animation(anims.SWORD_SWING)
            attachment.attach(me, ELEM_BLADES[idx], "related", 0)
            local tx = me.panel_x + me.facing
            if field.valid(tx, me.panel_y) then
                local dmg = bit32.band(int.u32(me.attack_damage + me.extra), 0xFFFF)
                hitbox.spawn(me, {
                    panel_x = tx,
                    panel_y = me.panel_y,
                    element = ELEM_IDS[idx],
                    z = 0x10_0000,
                    region = regions.wide,
                    hit_effect = ELEM_SPARKS[idx],
                    target = collision.hits_navis,
                    self_type = collision.slash,
                    damage = dmg,
                    hit_mod = 0,
                })
                local cx, cy = field.center(tx, me.panel_y)
                battle.effect(Vec3.new(cx, cy, 0x10_0000), FX.wide_slash, me.alliance)
                battle.play_sound(SFX.sword)
            end
        end
        s.timer += 1
        if s.timer >= 52 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 12. EvilCut (0x152): Non-dimming 2-panel step-forward (solid+unoccupied check!) ->
--     3 slashes (Wide `0c-0c` hit_mod=1, X `0c-0c` pal 2 hit_mod=1, WideLong `0c-35` hit_mod=3)
--     -> warp back!
-- =============================================================================
type EvilCutState = { timer: number, home_x: number, home_y: number, stepped: boolean }

local EVILCUT_ACTION = new.action {
    id = "pa/evilcut-action",
    state = { timer = "u16", home_x = "u8", home_y = "u8", stepped = "bool" },
    update = function(me: Object, s: EvilCutState)
        if me.step_init == 0 then
            s.home_x, s.home_y = me.panel_x, me.panel_y
            s.timer = 0
            s.stepped = false
            me:set_status("using_action", true)
            local dest_x, dest_y = me.panel_x + me.facing * 2, me.panel_y
            if field.valid(dest_x, dest_y) and field.check(dest_x, dest_y, SOLID_PANEL, OCCUPIED_PANEL) then
                s.stepped = true
                me.panel_x, me.panel_y = dest_x, dest_y
                me:set_coordinates_from_panel()
                me:update_collision_panels()
                me:set_animation(anims.SWORD_SWING)
                attachment.attach(me, swords.blade, "related", 0)
            else
                battle.effect(me.pos, FX.puff)
            end
            me.step_init = 4
        end
        if s.stepped then
            local slash_idx = if s.timer == 4 then 1 elseif s.timer == 14 then 2 elseif s.timer == 24 then 3 else 0
            if slash_idx > 0 then
                local tx = me.panel_x + me.facing
                if field.valid(tx, me.panel_y) then
                    local reg = if slash_idx == 1 then regions.wide elseif slash_idx == 2 then regions.x else regions.wide_long
                    local fx = if slash_idx == 1 then FX.wide_slash elseif slash_idx == 2 then FX.hero_slash else FX.cross_slash
                    local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    hitbox.spawn(me, {
                        panel_x = tx,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0x10_0000,
                        region = reg,
                        hit_effect = sparks.heavy,
                        target = collision.hits_navis,
                        self_type = collision.slash,
                        damage = bit32.band(dmg, 0xFFFF),
                        stamina = bit32.rshift(dmg, 16),
                        hit_mod = if slash_idx == 3 then 3 else 1,
                    })
                    local cx, cy = field.center(tx, me.panel_y)
                    battle.effect(Vec3.new(cx, cy, 0x10_0000), fx, me.alliance)
                    battle.play_sound(SFX.sword)
                end
            end
        end
        s.timer += 1
        if s.timer >= (if s.stepped then 36 else 12) then
            if s.stepped then
                me.panel_x, me.panel_y = s.home_x, s.home_y
                me:set_coordinates_from_panel()
                me:update_collision_panels()
                me.related1 = nil
            end
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 13 & 14. 2xHero (0x153, 10x70=700, 10f interval) & DeuxHero (0x15C, 7x70=490, 20f interval):
--   Family 0x0C (`eff 0x41`, NO AntiNavi): MegaMan stays visible alongside ProtoMan (`08-09`),
--   hits ENTIRE ENEMY AREA (`regions.other_area`) with `piercing_slash_break`, `hit_mod=3`!
-- =============================================================================
type HeroState = { hits: number, max_hits: number }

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
            local interval = if s.max_hits >= 10 then 10 else 20
            if me.timer % interval == 0 and s.hits < s.max_hits then
                s.hits += 1
                local region = regions.other_area[me.alliance]
                me.anim, me.anim_loaded = if s.hits % 2 == 1 then 5 else 4, 0xFF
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
                local tx, ty = enemy_target(me.alliance)
                local cx, cy = field.center(tx, ty)
                navi_helpers.dim_effect(Vec3.new(cx, cy, 0x10_0000), FX.big_slash, me.alliance)
                battle.play_sound(if s.hits % 2 == 1 then SFX.sword else SFX.buster)
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if s.hits >= s.max_hits and me.timer >= (s.max_hits - 1) * interval + 24 then
                navi_helpers.end_navi(me)
            end
        end,
        leave = navi_helpers.leave_beam(3, 15),
    },
}

local function hero_combo_hook(max_hits: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(HERO_COMBO_KIND, user, spec, true)
        if o then
            (o.state :: HeroState).max_hits = max_hits
        end
        return o
    end
end

-- =============================================================================
-- 15. HyperRat (0x154): Non-dimming physical Ratton missile (`0c-1f` pal 1, 4 px/t,
--     turns once vertically toward enemy, 500 Null non-piercing `hit_mod=2`, SFX 0xB0/0x76)!
-- =============================================================================
type HyperRatState = { turned: boolean, dir_x: number, dir_y: number }

local HYPERRAT_KIND = new.kind {
    id = "pa/hyperrat-missile",
    pool = "attack",
    state = { turned = "bool", dir_x = "i8", dir_y = "i8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.hyper_rat)
            sp.shadow = "ground"
            sp.palette = 1 -- ROM 0c-1F pal 1!
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local s = me.state :: HyperRatState
            s.turned = false
            s.dir_x = me.facing
            s.dir_y = 0
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 2) -- non-piercing, hit_mod=2
            me.collision:set_hit_effect(sparks.blast)
            me.collision:set_region(regions.single)
            me.collision:present()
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
                    battle.play_sound(SFX.blast)
                    battle.shake_camera(1, 20)
                end
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: HyperRatState
            if not s.turned then
                local opp_side = bit32.bxor(me.alliance, 1)
                for _, opp in battle.alive_actors(opp_side) do
                    if not opp:status("dead") and opp.panel_y ~= me.panel_y then
                        if (opp.panel_x - me.panel_x) * me.facing <= 0 then
                            s.turned = true
                            s.dir_x = 0
                            s.dir_y = if opp.panel_y > me.panel_y then 1 else -1
                            break
                        end
                    end
                end
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + s.dir_x * 0x04_0000), int.i32(p.y + s.dir_y * 0x04_0000), p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                battle.effect(me.pos, FX.puff)
                c:set_region(nil)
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
        end
        if s.timer == 5 then
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) and field.solid(sx, me.panel_y) then
                local o = battle.spawn(HYPERRAT_KIND)
                if o then
                    o.panel_x, o.panel_y = sx, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 0
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                end
            else
                battle.effect(me.pos, FX.puff)
            end
        end
        s.timer += 1
        if s.timer >= 20 then
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 16. EverCrse (0x155): Non-dimming 26t CrsShld guard (`0c-03` anim 6 pal 0, SFX 0x8C);
--     on block fires CrsShld bite (`0c-03` anim 9 pal 2, 100 dmg, SFX 0x111) AND arms
--     600-tick persistent counter aura (`api.arm_evercrse`)!
-- =============================================================================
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
        end
        if s.hits == 0 and me.collision.guard_dirs ~= 0 then
            s.hits = 1
            local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            crsshld_bite.spawn(me, dmg, 2)
            api.arm_evercrse(me.alliance, 600, bit32.band(dmg, 0xFFFF))
        end
        s.timer += 1
        if s.timer >= 26 then
            me.related1 = nil
            me:set_status("guard", false)
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 17. GelRain (0x156): Drops 6 individual MetaGel objects (`04-1c`, pal 0..3, SFX 0xDA/0xAC),
--     150 Aqua `thrown_break` (`hit_mod=3`), stealing up to 2 columns (6 panels)!
-- =============================================================================
type GelDropState = { pal: number, tick: number }

local GELRAIN_DROP_KIND = new.kind {
    id = "pa/gelrain-drop",
    pool = "attack",
    state = { pal = "u8", tick = "u8" },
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
            sp.shadow = "ground"
            sp.palette = s.pal
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 2, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0x90_0000)
            s.tick = 0
            battle.play_sound(SFX.metagel_fall)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GelDropState
            s.tick += 1
            if s.tick <= 14 then
                local p = me.pos
                me.pos = Vec3.new(p.x, p.y, math.max(0, int.i32(p.z - 0x0A_8000)))
            elseif s.tick == 15 then
                me.anim, me.anim_loaded = 3, 0xFF
                dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 2, -- aqua
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.aqua,
                    target = collision.hits_navis,
                    self_type = collision.thrown_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.effect(me.pos, FX.bubble_splash)
                battle.play_sound(SFX.bubble)
                local back_col = bit32.bxor(me.alliance, 1) * 5 + 1
                local panel = field.panel(me.panel_x, me.panel_y)
                if me.panel_x ~= back_col and panel and panel.alliance ~= me.alliance and field.check(me.panel_x, me.panel_y, 0, OCCUPIED_PANEL) then
                    field.set_alliance(me.panel_x, me.panel_y, me.alliance)
                end
            elseif s.tick >= 24 then
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type GelCtrlState = { dropped: number, targets: { number }, count: number }

local GELRAIN_KIND = new.kind {
    id = "pa/gelrain-controller",
    pool = "effect",
    state = { dropped = "u8", targets = "u8[6]", count = "u8" },
    update = dimming_chips.phases {
        name = "GelRain",
        effect = function(me: Object)
            local s = me.state :: GelCtrlState
            if me.phase_init == 0 then
                battle.play_sound(SFX.appear)
                local opp_side = bit32.bxor(me.alliance, 1)
                local n = 0
                local start_x, end_x, step_x = if me.alliance == 0 then 1 else 6, if me.alliance == 0 then 6 else 1, me.facing
                for x = start_x, end_x, step_x do
                    for y = 1, 3 do
                        local p = field.panel(x, y)
                        if p and p.alliance == opp_side and n < 6 then
                            n += 1
                            s.targets[n] = bit32.bor(x, bit32.lshift(y, 4))
                        end
                    end
                    if n >= 6 then
                        break
                    end
                end
                s.count = n
                s.dropped = 0
                me.timer = 0
                me.phase_init = 4
            end
            if s.dropped < s.count and me.timer % 18 == 4 then
                s.dropped += 1
                local packed = s.targets[s.dropped]
                local gx, gy = bit32.band(packed, 7), bit32.rshift(packed, 4)
                local g = battle.spawn(GELRAIN_DROP_KIND)
                if g then
                    g.panel_x, g.panel_y = gx, gy
                    g.alliance, g.flip = me.alliance, me.flip
                    g.element = 2
                    g.run_while_dimmed = true
                    g:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    ;(g.state :: GelDropState).pal = battle.rng_positive() % 4
                end
            end
            me.timer += 1
            if s.dropped >= s.count and me.timer >= math.max(30, s.count * 18 + 26) then
                dimming_chips.done(me)
            end
        end,
    },
}

-- =============================================================================
-- 18. PoisPhar (0x157): 300-HP destructible Pharaoh statue (`0c-29` anim 1, 6000t, 1 HP/t)!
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
                        poison_statue.spawn(user, tx, ty, 300, 1, 0)
                    end
                end
                me.timer = 24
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
-- 19. BodyGrd (0x158): Undims after 20t, throws 18 shurikens (1800 dmg) every 20t,
--     ALL 18 hits have `hit_mod=1` (`0c-1d` anim 0, SFX 0xB7/0x7B)!
-- =============================================================================
type StrikerState = { left: number, tick: number }

local BODYGRD_STRIKER = new.kind {
    id = "pa/bodygrd-striker",
    pool = "effect",
    state = { left = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local s = me.state :: StrikerState
            s.left = 18 -- ROM [r5+0x22] = 19 -> 18 shurikens!
            s.tick = 0
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: StrikerState
            if s.tick == 0 and s.left > 0 then
                s.left -= 1
                s.tick = 20 -- ROM 20t interval
                local tx, ty = shuriken.target_enemy(me)
                if tx and ty then
                    shuriken.spawn(me, tx, ty, 0, 1, me.damage) -- ALL 18 hits hit_mod=1!
                end
            else
                s.tick -= 1
            end
            if s.left == 0 and s.tick == 0 then
                me:set_lifecycle("destroy")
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
                    o:set_damage_word(me.damage)
                end
                battle.play_sound(SFX.appear)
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
-- 21. BigHeart (0x15A): AntiNavi-checkable! Summons Roll (`10-14`), performs
--     9x50 = 450 breaking hits (`hit_mod=3`), THEN heals user 300 HP AFTER attacking!
-- =============================================================================
type BigHeartState = { hits: number }

local BIGHEART_KIND = new.kind {
    id = "pa/bigheart-controller",
    pool = "effect",
    state = { hits = "u8" },
    update = navi_helpers.navi_phases {
        name = "BigHeart",
        no_anti_navi = true,
        user_returned = true,
        appear = navi_helpers.appear_roll(),
        effect = function(me: Object)
            local s = me.state :: BigHeartState
            if me.phase_init == 0 then
                local tx, ty = enemy_target(me.alliance)
                local stand_x = tx - me.facing
                if field.valid(stand_x, ty) then
                    navi_helpers.move_navi(me, stand_x, ty, 0)
                end
                navi_helpers.set_navi_anim(me, 4)
                me.timer = 0
                s.hits = 0
                me.phase_init = 4
            end
            if me.timer >= 6 and (me.timer - 6) % 10 == 0 and s.hits < 9 then
                s.hits += 1
                navi_helpers.set_navi_anim(me, 4)
                local tx, ty = enemy_target(me.alliance)
                dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = ty,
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
                local cx, cy = field.center(tx, ty)
                navi_helpers.dim_effect(Vec3.new(cx, cy, 0x10_0000), FX.flash)
                battle.play_sound(SFX.spreader)
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 96 then
                navi_helpers.end_navi(me)
            end
        end,
        -- ROM 0x080B6ECC -> 0x080D8252: leaps to sky, warps MegaMan back in, heals 300 HP (hooks AntiRecv!).
        leave = navi_helpers.roll_sky_heal_leave(function(_me: Object): number
            return 300
        end),
    },
}

-- =============================================================================
-- 22. GtsShoot (0x15B): Family 0x0C (`eff 0x33`, NO AntiNavi)!
--     MegaMan stays visible while GutsMan (`08-08`) materializes for 37t behind him,
--     then GutsMan hides real MegaMan and throws `00-00` (10 px/t) for 300 breaking!
-- =============================================================================
type GtsProjState = { done: boolean }

local GTSSHOOT_PROJ_KIND = new.kind {
    id = "pa/gtsshoot-megaman",
    pool = "attack",
    state = { done = "bool" },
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
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0x31, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            ;(me.state :: GtsProjState).done = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.breaking, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(SFX.burst)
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
            return me.timer >= 37
        end,
        effect = function(me: Object)
            if me.phase_init == 0 then
                local user = me.related1 or battle.player(me.alliance)
                if user then
                    dimming.hide_user(user)
                end
                navi_helpers.set_navi_anim(me, 7)
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local proj = battle.spawn(GTSSHOOT_PROJ_KIND)
                    if proj then
                        proj.panel_x, proj.panel_y = sx, me.panel_y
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
            if me.timer >= 45 then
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
-- 23. MomQuake (0x15D): Undims after 30t, spawns persistent 480t earthquake controller
--     dropping ~19 falling 200-dmg breaking boulders (`10-35`, NO panel cracking, SFX 0xD8/0x95)!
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
                    battle.hitbox(me, {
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
            local s = me.state :: QuakeState
            s.tick = 0
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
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
                battle.play_sound(SFX.appear)
                local sp = battle.spawn(MOMQUAKE_SPAWNER_KIND)
                if sp then
                    sp.alliance, sp.flip = me.alliance, me.flip
                    sp:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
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
-- 24. PrixPowr (0x15E): AntiNavi-checkable! Summons BowlMan (`08-0E`), rolls 6x300
--     breaking bowling projectiles (`10-44`, 5 px/t, SFX 0xE0) across rows y-1, y, y+1 twice!
--     Recipes ONLY allow KingManV5 / MistManV5 / BowlManV5!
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
            sp.shadow = "ground"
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
            battle.play_sound(SFX.bass_burst)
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
local PRIX_ROWS: { number } = { 1, 2, 3, 1, 2, 3 }

local PRIXPOWR_KIND = new.kind {
    id = "pa/prixpowr-controller",
    pool = "effect",
    state = { hits = "u8" },
    update = navi_helpers.navi_phases {
        name = "PrixPowr",
        appear = navi_helpers.appear_alpha(SPR.bowlman, false),
        effect = function(me: Object)
            local s = me.state :: CountState
            if me.phase_init == 0 then
                navi_helpers.set_navi_anim(me, 3)
                me.timer = 0
                s.hits = 0
                me.phase_init = 4
            end
            if me.timer == 24 then
                navi_helpers.set_navi_anim(me, 5)
            end
            if me.timer >= 30 and (me.timer - 30) % 14 == 0 and s.hits < 6 then
                s.hits += 1
                local row = PRIX_ROWS[s.hits]
                local sx = me.panel_x + me.facing
                if field.valid(sx, row) then
                    local b = battle.spawn(PRIXPOWR_BALL_KIND)
                    if b then
                        b.panel_x, b.panel_y = sx, row
                        b.alliance, b.flip = me.alliance, me.flip
                        b.run_while_dimmed = true
                        b:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    end
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if s.hits >= 6 and me.timer >= 30 + 6 * 14 + 34 then
                navi_helpers.end_navi(me)
            end
        end,
        leave = navi_helpers.leave_alpha(24, 0),
    },
}

-- =============================================================================
-- 25. MstrStyl (0x15F): Family 0x0C (`eff 0x53`, NO AntiNavi)! 8 Style-clone strikes
--     (ALL Null element 0, 100 dmg each, hit_mod=3) + 9th full-field piercing+breaking
--     blast (SFX 0xE6) = 900 Null!
-- =============================================================================
local MSTRSTYL_KIND = new.kind {
    id = "pa/mstrstyl-controller",
    pool = "effect",
    state = { hits = "u8" },
    update = navi_helpers.navi_phases {
        name = "MstrStyl",
        no_anti_navi = true,
        user_stays = true,
        post_wait = 15,
        appear = function(me: Object): boolean
            if me.phase_init == 0 then
                local user = me.related1 or battle.player(me.alliance)
                if user then
                    dimming.hide_user(user)
                end
                navi_helpers.begin_navi(me, SPR.megaman, 0, true)
                battle.play_sound(SFX.antiswrd)
                battle.palette_flash(1, 14, true, true)
                me.timer = 0
                me.phase_init = 4
            end
            me.sprite.palette = ((me.timer // 4) * 3) % 30
            me:update_sprite_while_dimmed()
            me.timer += 1
            return me.timer >= 40
        end,
        effect = function(me: Object)
            local s = me.state :: CountState
            if me.phase_init == 0 then
                me.timer = 0
                s.hits = 0
                me.phase_init = 4
            end
            if me.timer % 12 == 0 and s.hits < 8 then
                s.hits += 1
                local tx, ty = enemy_target(me.alliance)
                local is_sword = (s.hits % 3) == 2
                local reg = if is_sword then regions.wide else regions.single
                me.sprite.palette = (s.hits * 4) % 40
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
                battle.play_sound(if is_sword then SFX.sword else SFX.flash)
            elseif me.timer == 96 then
                battle.play_sound(SFX.charge)
                battle.palette_flash(1, 16, true, true)
            elseif me.timer == 124 then
                -- 9th hit: full-field Null piercing+breaking blast (SFX 0xE6)!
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
                battle.play_sound(SFX.mstrstyl_finish)
                battle.shake_camera(3, 60)
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 154 then
                navi_helpers.abort_navi(me)
            end
        end,
    },
}

-- =============================================================================
-- 26. BassGS (0x138): Vanishing World (NO DarkHole/DarkLicense check!)
--     Warps MegaMan out, summons Bass (`08-12`, 49t blue shader + alpha fade-in),
--     fires `10-54` (`bass-vanish`, SFX 0x93 -> 0xD3) hitting the 8-panel diamond
--     Vanishing World region (700 Null)!
-- =============================================================================
local BASSGS_KIND = new.kind {
    id = "pa/bassgs-controller",
    pool = "effect",
    update = navi_helpers.navi_phases {
        name = "BassGS",
        appear = navi_helpers.appear_shader(SPR.bass, 10, 6, 11, 32, nil, false),
        effect = function(me: Object)
            if me.phase_init == 0 then
                if not field.solid(me.panel_x, me.panel_y) then
                    navi_helpers.end_navi(me)
                    return
                end
                navi_helpers.set_navi_anim(me, 0x0D)
                battle.play_sound(SFX.fade)
                battle.palette_flash(0, 14, true, true)
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 16 then
                dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = VANISHING_WORLD_REGION,
                    hit_effect = sparks.blast,
                    target = collision.hits_navis,
                    self_type = collision.piercing_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(me.panel_x, me.panel_y, VANISHING_WORLD_REGION, me.alliance, FX.vanish, 0x10_0000)
                battle.play_sound(SFX.vanish)
                battle.shake_camera(3, 24)
                battle.palette_flash(1, 12, true, true)
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 44 then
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
            return dimming_chips.spawn(TIMEBOM_CTRL, user, spec)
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
        lockout = 0,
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
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 7, sequence = { spreaders.bubbler, spreaders["bub-v"], spreaders.bublside } },
            { order = 52, code_run = { chip = spreaders.bubbler, count = 3 } },
            { order = 53, code_run = { chip = spreaders["bub-v"], count = 3 } },
            { order = 54, code_run = { chip = spreaders.bublside, count = 3 } },
        },
        action = make_big_spreader("bubsprd/action", 2, BUB_BURST),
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
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 8, sequence = { spreaders.heatshot, spreaders["heat-v"], spreaders.heatside } },
            { order = 55, code_run = { chip = spreaders.heatshot, count = 3 } },
            { order = 56, code_run = { chip = spreaders["heat-v"], count = 3 } },
            { order = 57, code_run = { chip = spreaders.heatside, count = 3 } },
        },
        action = make_big_spreader("heatsprd/action", 1, HEAT_BURST),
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
        lockout = 0,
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
            { order = 40, sequence = { utilities.crsshld1, utilities.crsshld2, utilities.crsshld3 } },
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
            return dimming_chips.spawn(GELRAIN_KIND, user, spec, true)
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
            return dimming_chips.spawn(POISPHAR_CTRL, user, spec)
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
            return dimming_chips.spawn(BODYGRD_CTRL, user, spec, true)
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
            return dimming_chips.spawn(BIGHEART_KIND, user, spec, true)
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
            return dimming_chips.spawn(GTSSHOOT_KIND, user, spec)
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
            return dimming_chips.spawn(MOMQUAKE_KIND, user, spec, true)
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
            return dimming_chips.spawn(PRIXPOWR_KIND, user, spec, true)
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
            return dimming_chips.spawn(MSTRSTYL_KIND, user, spec, true)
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
            return dimming_chips.spawn(BASSGS_KIND, user, spec, true)
        end,
    },
}

return chips
