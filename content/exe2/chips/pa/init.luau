--!strict
-- EXE2 Complete Program Advances (all 32 PAs: IDs 272..=303 / `0x110..=0x12F`).
-- Verified against AE2E (US) & AE2J (JP) `ProgramAdvanceTable3` (`0x0800BD50`) & `ProgramAdvanceTable5` (`0x0800C0A8`):
--   - CRITICAL ORDERING: Orders 1..8 register all 8 5-chip Omega code-runs (`count = 5`) BEFORE
--     Orders 9..16 register the 8 3-chip Zeta code-runs (`count = 3`), matching ROM `L = 5 -> 4 -> 3`
--     scan priority so 5 consecutive letters (`A-B-C-D-E`) form Omega rather than Zeta!
--   - Orders 17..45 register all 16 Sequence PAs (including V1/V2/V3 Navi and 4 Gospel variants).

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local blades = require("./sword")
local bodies = require("./body")
local bombs = require("./bomb")
local bombs_lib = require("../lib/bombs")
local cannons = require("./cannon")
local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local fields = require("./field")
local hitbox = require("../lib/hitbox")
local navi_helpers = require("./navis/helpers")
local navis = require("./navis")
local punches = require("./punch")
local ranged = require("./ranged")
local regions = require("@exelib/regions")
local shuriken = require("../objects/shuriken")
local sparks = require("../lib/sparks")
local spreaders = require("./spreader")
local supports = require("./support")
local swords = require("../lib/swords")
local waves = require("./wave")
local zeta = require("../lib/zeta")

local SOLID_PANEL = 0x10
local OCCUPIED_PANEL = 0x3F880080
local DRAIN_ELEMENT = 5
local DRAIN_DAMAGE = 1
local DRAIN_COUNTER = 0x81

local PA_CODES: { string } = {}
local SWORD_HIT = { hits = collision.hits_navis, is = collision.slash }

local SPR = {
    megaman = asset.sprite("megaman"),
    shadoman = asset.sprite("shadoman"),
    gospel = asset.sprite("gospel"),
    gutsman = asset.sprite("gutsman"),
    protoman = asset.sprite("protoman"),
    bass = asset.sprite("bass"),
    gateman = asset.sprite("gateman"),
    roll = asset.sprite("roll"),
    sword = asset.sprite("sword"),
    life_sword = asset.sprite("life-sword"),
    punch = asset.sprite("guts-punch"),
    cannon = asset.sprite("cannon"),
    burst = asset.sprite("spreader-burst"),
    anubis = asset.sprite("anubis"),
    pharaohman = asset.sprite("pharaohman"),
    timebomb = asset.sprite("timebomb"),
    timebomb_plus = asset.sprite("timebomb-plus"),
    crsshld = asset.sprite("crsshld"),
    explosion = asset.sprite("explosion"),
    puff = asset.sprite("small-puff"),
    charge_glow = asset.sprite("charge-glow"),
    hit_spark = asset.sprite("hit-spark"),
    shot = asset.sprite("spreader-shot"),
    heal = asset.sprite("heal"),
    dash = asset.sprite("dash"),
    gater_1 = asset.sprite("gater-1"),
    gater_2 = asset.sprite("gater-2"),
    gater_3 = asset.sprite("gater-3"),
    gater_4 = asset.sprite("gater-4"),
    gater_5 = asset.sprite("gater-5"),
    gater_6 = asset.sprite("gater-6"),
    gater_7 = asset.sprite("gater-7"),
}

local LOOKS = {
    punch_arm = attachment.look { sprite = SPR.punch, palette = 0 },
    cannon_arm = attachment.look { sprite = SPR.cannon, palette = 2 },
    crsshld = attachment.look { sprite = SPR.crsshld, palette = 0 },
    gateman_chest = attachment.look { sprite = SPR.gateman, palette = 0 },
}

local FX = {
    blast = new.effect { sprite = SPR.explosion, anim = 0, palette = 0, steps = 24 },
    puff = new.effect { sprite = SPR.puff, anim = 1, palette = 0, steps = 14 },
    warp = new.effect { sprite = SPR.puff, anim = 0, palette = 0, steps = 8 },
    burst = new.effect { sprite = SPR.burst, anim = 0, palette = 0, steps = 12 },
    life_slash = new.effect { sprite = SPR.life_sword, anim = 0, palette = 0, steps = 15 },
    hero_slash = new.effect { sprite = SPR.sword, anim = 0, palette = 0, steps = 12 },
    spark = new.effect { sprite = SPR.hit_spark, anim = 0, palette = 0, steps = 6 },
    heal = new.effect { sprite = SPR.heal, anim = 0, palette = 0, steps = 16 },
    charge = new.effect { sprite = SPR.charge_glow, anim = 0, palette = 0, steps = 30 },
}

local SFX = {
    buster = asset.sound("buster-shot"),
    appear = asset.sound("appear"),
    cannon = asset.sound("cannon"),
    sword = asset.sound("sword-swing"),
    big_sword = asset.sound("big-sword-swing"),
    blast = asset.sound("hit-bomb"),
    big_blast = asset.sound("big-explosion"),
    gater_shot = asset.sound("aura-strip"), -- AE2E `0x113` (`0x080B7B20`)
    throw = asset.sound("minibomb-throw"),
    crack = asset.sound("panel-crack"),
    spreader = asset.sound("spreader"),
    flame = asset.sound("flamethrower"),
    tick = asset.sound("timebomb-tick"),
    tick_last = asset.sound("timebomb-last"),
    shield = asset.sound("shield"),
    fade = asset.sound("fade"),
    burst = asset.sound("burst"),
    warp = asset.sound("warp"),
    charged = asset.sound("buster-charged"),
    lightning = asset.sound("lightning"),
    pa_roll = asset.sound("pa-roll"),
    quake = asset.sound("quake"),
    poison = asset.sound("poison-cloud"),
    recover = asset.sound("sfx-recover"),
}

local function dim_spawn(kind: Kind, user: Object, spec: DimmingChipSpec, side_only: boolean?): Object?
    local o = dimming_chips.spawn(kind, user, spec, side_only)
    if o and spec.bonus ~= 0 then
        o:set_damage_word(dimming_chips.damage_plus(o, spec.bonus))
    end
    return o
end

local function frontmost_enemy_free_panel(side: number): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local start_x, end_x, step_x = if side == 0 then 1 else 6, if side == 0 then 6 else 1, if side == 0 then 1 else -1
    local x = start_x
    while (step_x > 0 and x <= end_x) or (step_x < 0 and x >= end_x) do
        local rows: { number } = {}
        for y = 1, 3 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and field.check(x, y, SOLID_PANEL, OCCUPIED_PANEL) then
                table.insert(rows, y)
            end
        end
        if #rows > 0 then
            local ry = rows[(battle.rng_positive() % #rows) + 1]
            return x, ry
        end
        x += step_x
    end
    return nil, nil
end

local function random_own_free_panel(side: number): (number?, number?)
    local list: { number } = {}
    for y = 1, 3 do
        for x = 1, 6 do
            local p = field.panel(x, y)
            if p and p.alliance == side and field.check(x, y, SOLID_PANEL, OCCUPIED_PANEL) then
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

local function darkness_damage(_side: number, _chip: Chip): number
    return 3000
end

-- =============================================================================
-- 1. Zeta (300f = 5.0s) & Omega (600f = 10.0s) Rapid-Fire PA Actions:
--    `z-canon1..3`, `z-ball`, `z-raton1..3`, `o-canon1..3`, `o-ball`, `o-raton1..3`
-- =============================================================================
local function make_zeta_action(id: string, chip: Chip?, canon_tier: number): Action
    return new.action {
        id = id,
        update = function(me: Object)
            zeta.activate(me, chip, canon_tier, 300)
        end,
    }
end

local function make_omega_action(id: string, chip: Chip?, canon_tier: number): Action
    return new.action {
        id = id,
        update = function(me: Object)
            zeta.omega(me, chip, canon_tier)
        end,
    }
end

-- =============================================================================
-- 2. H-Burst (`275`, 5 bursts) & M-Burst (`283`, 10 bursts):
--    Row-probing shot that erupts into 5 (H-Burst) or 10 (M-Burst) alternating
--    `regions.x` / `regions.plus` 100-damage piercing bursts on impact!
-- =============================================================================
type BurstShotState = { stage: number, blasts: number, max_blasts: number, tick: number }

local BURST_SHOT_KIND = new.kind {
    id = "pa/burst-shot",
    pool = "attack",
    state = { stage = "u8", blasts = "u8", max_blasts = "u8", tick = "u8" },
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
            local s = me.state :: BurstShotState
            s.stage = 0
            s.blasts = 0
            s.tick = 0
            if s.max_blasts == 0 then
                s.max_blasts = 5
            end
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
            local s = me.state :: BurstShotState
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
                    battle.region_effects(me.panel_x, me.panel_y, regions.x, me.alliance, FX.puff, 0x10_0000)
                    battle.play_sound(SFX.burst)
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
                        hit_mod = if s.blasts >= s.max_blasts then 3 else 0,
                    })
                    battle.region_effects(me.panel_x, me.panel_y, reg, me.alliance, FX.puff, 0x10_0000)
                    battle.play_sound(SFX.burst)
                    if s.blasts >= s.max_blasts then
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

type BurstActState = { timer: number, fired: boolean }

local function make_burst_action(id: string, max_blasts: number): Action
    return new.action {
        id = id,
        state = { timer = "u16", fired = "bool" },
        update = function(me: Object, s: BurstActState)
            if me.step_init == 0 then
                me:set_animation(anims.buster_shoot(me))
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                s.fired = false
                me.step_init = 4
                return
            end
            if not s.fired then
                if me.sprite.steps >= 3 then
                    s.fired = true
                    s.timer = 15
                    battle.play_sound(SFX.spreader)
                    battle.effect(me.pos, FX.burst, bit32.bxor(me.alliance, me.flip))
                    local sx = me.panel_x + me.facing
                    if field.valid(sx, me.panel_y) then
                        local o = battle.spawn(BURST_SHOT_KIND)
                        if o then
                            o.panel_x, o.panel_y = sx, me.panel_y
                            o.alliance, o.flip = me.alliance, me.flip
                            o.element = 0
                            o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                            ;(o.state :: BurstShotState).max_blasts = max_blasts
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
end

-- =============================================================================
-- 3. Arrows (`288`): 10 rapid 100-damage stream arrows down MegaMan's row!
-- =============================================================================
local ARROW_SHOT_KIND = new.kind {
    id = "pa/arrow-shot",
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
            sp:load(SPR.shot)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x16_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.plain)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x10_0000), p.y, p.z)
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

type ArrowsState = { timer: number, shots: number }

local ARROWS_ACTION = new.action {
    id = "arrows/action",
    state = { timer = "u16", shots = "u8" },
    update = function(me: Object, s: ArrowsState)
        if me.step_init == 0 then
            me:set_animation(anims.CANNON_RAISE)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, LOOKS.cannon_arm, "related", 0)
            s.timer = 0
            s.shots = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.shots < 10 and s.timer >= 5 and (s.timer - 5) % 5 == 0 then
            s.shots += 1
            battle.play_sound(SFX.buster)
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) then
                local o = battle.spawn(ARROW_SHOT_KIND)
                if o then
                    o.panel_x, o.panel_y = sx, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 0
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                end
            end
        end
        if s.shots >= 10 and s.timer >= 62 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 4. UltraBmb (`289`): 400-damage 3x3 (`regions.square`) thrown bomb!
-- =============================================================================
local ULTRABMB_VAR = bombs_lib.variant {
    collision = {
        is = collision.attack,
        hits = collision.hits_navis,
    },
    hit_mod = 3,
    palette = 0,
    anim = 1,
    blast = regions.square,
}

type ThrowActState = { timer: number }

local ULTRABMB_THROWER = bombs_lib.thrower(ULTRABMB_VAR)

local ULTRABMB_ACTION = new.action {
    id = "ultrabmb/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ThrowActState)
        if me.step_init == 0 then
            me:set_animation(anims.BOMB_THROW)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, bombs_lib.held, "related", 0)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 7 then
            battle.play_sound(SFX.throw)
        elseif s.timer == 9 then
            me.related1 = nil
            local p = me.pos
            local origin = Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
            local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            ULTRABMB_THROWER.throw(me, origin, damage)
        elseif s.timer >= 22 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 5. LifeSrd1..3 (`290..292`): 400 / 500 / 600 damage 2x3 (`regions.wide_long`) slash!
-- =============================================================================
local function make_lifesrd_action(id: string): Action
    return swords.slash {
        id = id,
        blade = swords.life_blade,
        hit = { region = regions.wide_long, collision = SWORD_HIT, hit_mod = 3 },
        effect = FX.life_slash,
        sound = swords.big_swing,
    }
end

-- =============================================================================
-- 6. Punch (`293`): Machine-Gun Punch — 8 rapid 80-damage Break punches ahead!
-- =============================================================================
type PunchPaState = { timer: number, hits: number }

local PUNCH_PA_ACTION = new.action {
    id = "punch/action",
    state = { timer = "u16", hits = "u8" },
    update = function(me: Object, s: PunchPaState)
        if me.step_init == 0 then
            me:set_animation(anims.GUTPUNCH)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, LOOKS.punch_arm, "related", 0)
            s.timer = 0
            s.hits = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.hits < 8 and s.timer >= 4 and (s.timer - 4) % 5 == 0 then
            s.hits += 1
            battle.play_sound(SFX.sword)
            local tx = me.panel_x + me.facing
            if field.valid(tx, me.panel_y) then
                local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                hitbox.spawn(me, {
                    panel_x = tx,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.heavy,
                    target = collision.hits_navis,
                    self_type = collision.breaking,
                    damage = bit32.band(word, 0xFFFF),
                    stamina = bit32.rshift(word, 16),
                    hit_mod = if s.hits >= 8 then 3 else 0,
                })
                local cx, cy = field.center(tx, me.panel_y)
                battle.effect(Vec3.new(cx, cy, 0x14_0000), FX.spark, bit32.bxor(me.alliance, me.flip))
            end
        end
        if s.hits >= 8 and s.timer >= 48 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 7. Curse (`294`): CrsShld guard that counters with a fast 500-damage bite!
-- =============================================================================
local CURSE_BITE_KIND = new.kind {
    id = "pa/curse-bite",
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
            sp:load(SPR.crsshld)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x0C_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0E_0000), p.y, p.z)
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

type CurseActState = { timer: number, bit: boolean }

local CURSE_ACTION = new.action {
    id = "curse/action",
    state = { timer = "u16", bit = "bool" },
    update = function(me: Object, s: CurseActState)
        if me.step_init == 0 then
            me:set_animation(anims.idle(me))
            me:set_status("guard", true)
            me:set_status("using_action", true)
            attachment.attach(me, LOOKS.crsshld, "related", 0)
            battle.play_sound(SFX.shield)
            s.timer = 0
            s.bit = false
            me.step_init = 4
            return
        end
        s.timer += 1
        if not s.bit and me.collision.guard_dirs ~= 0 then
            s.bit = true
            me.related1 = nil
            me:set_status("guard", false)
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) then
                local b = battle.spawn(CURSE_BITE_KIND)
                if b then
                    b.panel_x, b.panel_y = sx, me.panel_y
                    b.alliance, b.flip = me.alliance, me.flip
                    b.element = 0
                    b:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                end
            end
            s.timer = 30
        end
        if s.timer >= 42 then
            me.related1 = nil
            me:set_status("guard", false)
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 8. TimeBom+ (`295`, `timebom`): Dimming 200-HP countdown obstacle blasting
--    the entire area (`500` piercing damage) of whichever side it stands on!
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
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        local s = me.state :: TimeBomPlusState
        s.sub = 0
        s.ticks = 60
        me.anim, me.anim_loaded = 1, 0xFF
        battle.play_sound(SFX.tick)
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = timebom_plus_destroy,
    [5] = obstacle.slide,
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
            me.anim, me.anim_loaded = 2, 0xFF
            battle.play_sound(SFX.tick)
        elseif s.sub == 4 then
            s.sub = 8
            s.ticks = 60
            me.anim, me.anim_loaded = 3, 0xFF
            battle.play_sound(SFX.tick)
        elseif s.sub == 8 then
            s.sub = 12
            s.ticks = 30
            me.anim, me.anim_loaded = 4, 0xFF
            battle.play_sound(SFX.tick_last)
        else
            local cur_panel = field.panel(me.panel_x, me.panel_y)
            local target_side = if cur_panel then cur_panel.alliance else bit32.bxor(me.alliance, 1)
            local attacker_side = bit32.bxor(target_side, 1)
            me.alliance, me.flip = attacker_side, 0
            local area = regions.other_area[attacker_side]
            hitbox.spawn(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 0, -- Null (`AE2E` `0x080AA968`)!
                z = 0,
                region = area,
                hit_effect = sparks.blast,
                target = collision.hits_both_sides,
                self_type = collision.piercing,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 3,
            })
            battle.region_effects(me.panel_x, me.panel_y, area, attacker_side, FX.blast, 0)
            battle.play_sound(SFX.big_blast)
            battle.shake_camera(2, 48)
            me.hp = 1
            me:set_action(2)
        end
    end,
}
TIMEBOM_PLUS_ACTIONS[8] = TIMEBOM_PLUS_ACTIONS[6]

local TIMEBOM_PLUS_OBJ = new.kind {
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
            sp:load(SPR.timebomb_plus)
            sp.shadow = "ground"
            sp:set_flip(0)
            me.anim, me.anim_loaded = 0, 0
            sp:set_animation(0)
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 300, 300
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
            if not battle.time_up() and not battle.dimmed() then
                local a = obstacle.react(me, "destroys")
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

local TIMEBOM_PLUS_CTRL = new.kind {
    id = "pa/timebom-plus-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "TimeBom+",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local rx, ry = frontmost_enemy_free_panel(me.alliance)
                if rx and ry then
                    local o = battle.spawn(TIMEBOM_PLUS_OBJ)
                    if o then
                        o.panel_x, o.panel_y = rx, ry
                        o.alliance, o.flip = me.alliance, me.flip
                        o.hp, o.max_hp = 300, 300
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
-- 9. HvyStamp (`296`): Dimming MegaMan leaps onto enemy target for 800 Break
--    damage + cracks/breaks panel (`Quake1 + Quake2 + Quake3`)!
-- =============================================================================
type HvyStampState = { stage: number, tx: number, ty: number }

local HVYSTAMP_CTRL = new.kind {
    id = "pa/hvystamp-controller",
    pool = "effect",
    state = { stage = "u8", tx = "u8", ty = "u8" },
    update = navi_helpers.navi_phases {
        name = "HvyStamp",
        no_anti_navi = true,
        appear = function(me: Object): boolean
            if me.phase_init == 0 then
                navi_helpers.begin_navi(me, SPR.megaman, false)
                local tx, ty = navi_helpers.enemy_target(me.alliance)
                local s = me.state :: HvyStampState
                s.stage = 0
                s.tx, s.ty = tx, ty
                navi_helpers.move_navi(me, tx, ty, 0x78_0000)
                battle.play_sound(SFX.warp)
                me.timer = 0
                me.phase_init = 4
            end
            me.timer += 1
            me:update_sprite_while_dimmed()
            return me.timer >= 8
        end,
        effect = function(me: Object)
            local s = me.state :: HvyStampState
            if me.phase_init == 0 then
                me.timer = 0
                me.phase_init = 4
            end
            me.timer += 1
            if s.stage == 0 then
                local z = math.max(0, 0x78_0000 - me.timer * 0x0C_0000)
                navi_helpers.move_navi(me, s.tx, s.ty, z)
                if z == 0 then
                    s.stage = 1
                    me.timer = 0
                    navi_helpers.dim_hitbox(me, {
                        panel_x = s.tx,
                        panel_y = s.ty,
                        element = 0,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.heavy,
                        target = collision.hits_navis,
                        self_type = collision.breaking,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    if not field.break_empty(s.tx, s.ty) then
                        field.crack(s.tx, s.ty)
                    end
                    local cx, cy = field.center(s.tx, s.ty)
                    navi_helpers.dim_effect(Vec3.new(cx, cy, 0), FX.blast, me.alliance)
                    battle.play_sound(SFX.quake)
                    battle.shake_camera(3, 36)
                end
            elseif me.timer >= 20 then
                navi_helpers.end_navi(me)
            end
            me:update_sprite_while_dimmed()
        end,
        leave = navi_helpers.leave_standard(),
    },
}

-- =============================================================================
-- 10. PoisPhar (`297`): Dimming Class-1 300-HP Poison Pharaoh coffin (`08-11` anim `3`)
--     dropped on a random own panel (`20`f from `z=160`, `6000`f lifetime) that drains
--     grounded enemy HP every 1 frame (`60` HP/sec, `AE2E` `0x080B51B4`)!
-- =============================================================================
type PoisPharObjState = { drop_ticks: number }

local POISPHAR_OBJ = new.kind {
    id = "pa/poisphar-statue",
    pool = "attack",
    state = { drop_ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if
                battle.over()
                or not field.valid(me.panel_x, me.panel_y)
                or not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL)
            then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.pharaohman)
            sp.shadow = "ground"
            sp.palette = 0
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 3, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0xA0_0000)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 300, 300
            me.timer = 6000
            ;(me.state :: PoisPharObjState).drop_ticks = 20
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            local s = me.state :: PoisPharObjState
            if s.drop_ticks > 0 then
                s.drop_ticks -= 1
                me.pos = Vec3.new(me.pos.x, me.pos.y, s.drop_ticks * 0x08_0000)
                if battle.over() or me.hp == 0 or not field.solid(me.panel_x, me.panel_y) then
                    c:set_region(nil)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                c:present()
                if battle.dimmed() then
                    me:update_sprite_while_dimmed()
                else
                    me:update_sprite()
                end
                return
            end
            obstacle.take_hits(me)
            me:hit_spark()
            if battle.over() or me.hp <= 0 or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                obstacle.unregister(me)
                battle.effect(me.pos, FX.puff)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            -- AE2E `0x080B51B4`: period = 1 frame (`60` HP/sec direct drain)!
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

local POISPHAR_CTRL = new.kind {
    id = "pa/poisphar-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "PoisPhar",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local tx, ty = random_own_free_panel(me.alliance)
                if tx and ty and field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                    local o = battle.spawn(POISPHAR_OBJ)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = me.alliance, me.flip
                        o.hp, o.max_hp = 300, 300
                        o.run_while_dimmed = true
                        obstacle.register(o, me.alliance, 1)
                    end
                    battle.play_sound(SFX.poison)
                else
                    battle.effect(me.pos, FX.puff)
                end
                me.timer = 24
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

-- =============================================================================
-- 11. Gater (`298`, AE2E `DimChip35_Gater` `0x080C7240` + `Atk 0x88` `0x080B7A8C`):
--     SCREEN-DIMMING PA (`family = 24, sub = 57`, `ChipAct24` -> `StartDimmingChipSequence`)!
--     Spawns PA MegaMan at `(mm.x, mm.y)` + GateMan at `(mm.x + facing, mm.y)` (fizzles if
--     blocked/missing), opens chest gate, and fires `3 x 3 = 9` 2D aimed cyber-creatures
--     (`100`+plus Null, `hit_mod = 3`, `4`f apart, SFX `0x113`) that detonate on `Prism`!
-- =============================================================================
local GATER_CREATURES: { { sprite: SpriteAsset, anim: number } } = {
    { sprite = SPR.dash, anim = 0 },
    { sprite = SPR.gater_1, anim = 1 },
    { sprite = SPR.gater_2, anim = 0 },
    { sprite = SPR.gater_3, anim = 0 },
    { sprite = SPR.gater_4, anim = 13 },
    { sprite = SPR.gater_5, anim = 0 },
    { sprite = SPR.gater_6, anim = 0 },
    { sprite = SPR.gater_7, anim = 0 },
}

type GaterShotState = { vx: number, vy: number, pick: number }

local GATER_SOLDIER_KIND = new.kind {
    id = "pa/gater-soldier",
    pool = "attack",
    state = { vx = "i32", vy = "i32", pick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: GaterShotState
            local entry = GATER_CREATURES[(s.pick % 8) + 1]
            me.visible = true
            local sp = me.sprite
            sp:load(entry.sprite)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = entry.anim, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            me.run_while_dimmed = true
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.piercing, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(SFX.gater_shot)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                c:set_region(nil)
                local fx = battle.effect(me.pos, FX.puff)
                if fx then
                    fx.run_while_dimmed = true
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GaterShotState
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + s.vx), int.i32(p.y + s.vy), p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            if battle.dimmed() then
                me:update_sprite_while_dimmed()
            else
                me:update_sprite()
            end
        else
            me:destroy()
        end
    end,
}

type GaterCtrlState = { spawned: number, fizzled: boolean, gate_x: number, gate_y: number }

local GATER_CTRL = new.kind {
    id = "pa/gater-controller",
    pool = "effect",
    state = { spawned = "u8", fizzled = "bool", gate_x = "u8", gate_y = "u8" },
    update = navi_helpers.navi_phases {
        name = "Gater",
        no_anti_navi = true,
        user_stays = true,
        appear = function(me: Object): boolean
            local s = me.state :: GaterCtrlState
            if me.phase_init == 0 then
                local side = me.alliance
                local dir = if side == 0 then 1 else -1
                local user = me.related1 or battle.player(side)
                local ux = if user then user.panel_x else me.panel_x
                local uy = if user then user.panel_y else me.panel_y
                local gx = ux + dir
                -- AE2E `0x080A1BC8`: GateMan spawns at `(mm.x + facing, mm.y)` — fizzles if invalid/blocked!
                if not field.valid(gx, uy) or not field.check(gx, uy, SOLID_PANEL, OCCUPIED_PANEL) then
                    s.fizzled = true
                    battle.play_sound(SFX.fade)
                    return true
                end
                s.fizzled = false
                s.gate_x, s.gate_y = gx, uy
                navi_helpers.begin_navi(me, SPR.gateman, true)
                navi_helpers.move_navi(me, gx, uy, 0)
                me.anim, me.anim_loaded = 6, 0xFF
                me.timer = 0
                me.phase_init = 4
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            return me.timer >= 14
        end,
        effect = function(me: Object)
            local s = me.state :: GaterCtrlState
            if s.fizzled then
                navi_helpers.end_navi(me)
                return
            end
            if me.phase_init == 0 then
                s.spawned = 0
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer > 0 then
                me.timer -= 1
                me:update_sprite_while_dimmed()
                if s.spawned >= 9 and me.timer == 0 then
                    navi_helpers.end_navi(me)
                end
                return
            end
            if s.spawned < 9 then
                s.spawned += 1
                local side = me.alliance
                local dir = if side == 0 then 1 else -1
                local tx, ty = navi_helpers.enemy_target(side)
                local sx, sy = field.center(s.gate_x, s.gate_y)
                local ex, ey = field.center(tx, ty)
                local dx = ex - sx
                local dy = ey - sy
                local steps = math.max(1, math.floor(math.abs(dx) / (0x0A_0000)))
                local vx = if (dx * dir) > 0 then math.floor(dx / steps) else (dir * 0x0A_0000)
                local vy = if (dx * dir) > 0 then math.floor(dy / steps) else 0
                local o = battle.spawn(GATER_SOLDIER_KIND)
                if o then
                    o.panel_x, o.panel_y = s.gate_x, s.gate_y
                    o.alliance, o.flip = side, me.flip
                    o.element = 0
                    o.run_while_dimmed = true
                    o:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                    local os = o.state :: GaterShotState
                    os.vx = vx
                    os.vy = vy
                    os.pick = battle.rng_positive() % 8
                end
                me.timer = if s.spawned >= 9 then 32 else 4
            end
            me:update_sprite_while_dimmed()
        end,
        leave = navi_helpers.leave_standard(),
    },
}

-- =============================================================================
-- 12. GtsShoot (`299`): Dimming GutsMan hurls MegaMan down the row for 400 Break!
-- =============================================================================
local GTSSHOOT_CTRL = new.kind {
    id = "pa/gtsshoot-controller",
    pool = "effect",
    update = navi_helpers.navi_phases {
        name = "GtsShoot",
        user_stays = true,
        appear = navi_helpers.appear_standard(SPR.gutsman, true),
        effect = function(me: Object)
            if me.phase_init == 0 then
                local side = me.alliance
                local dir = if side == 0 then 1 else -1
                local tx = math.clamp(me.panel_x + dir, 1, 6)
                navi_helpers.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = regions.row,
                    hit_effect = sparks.heavy,
                    target = collision.hits_navis,
                    self_type = collision.breaking,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(tx, me.panel_y, regions.row, side, FX.blast, 0)
                battle.play_sound(SFX.quake)
                battle.shake_camera(2, 24)
                me.timer = 20
                me.phase_init = 4
            end
            if me.timer > 0 then
                me.timer -= 1
            end
            me:update_sprite_while_dimmed()
            if me.timer == 0 then
                navi_helpers.end_navi(me)
            end
        end,
        leave = navi_helpers.leave_standard(),
    },
}

-- =============================================================================
-- 13. BigHeart (`300`): Dimming Roll strikes enemy for 300 + FULL HP HEAL!
-- =============================================================================
type BigHeartState = { stage: number }

local BIGHEART_CTRL = new.kind {
    id = "pa/bigheart-controller",
    pool = "effect",
    state = { stage = "u8" },
    update = navi_helpers.navi_phases {
        name = "BigHeart",
        appear = navi_helpers.appear_standard(SPR.roll, false),
        effect = function(me: Object)
            local s = me.state :: BigHeartState
            if me.phase_init == 0 then
                s.stage = 0
                me.timer = 0
                me.phase_init = 4
            end
            me.timer += 1
            if s.stage == 0 and me.timer == 6 then
                s.stage = 1
                local tx, ty = navi_helpers.enemy_target(me.alliance)
                navi_helpers.move_navi(me, tx, ty, 0)
                navi_helpers.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = 0,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.heavy,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                local cx, cy = field.center(tx, ty)
                navi_helpers.dim_effect(Vec3.new(cx, cy, 0x10_0000), FX.blast, me.alliance)
                battle.play_sound(SFX.pa_roll)
            elseif s.stage == 1 and me.timer == 22 then
                s.stage = 2
                local user = me.related1 or battle.player(me.alliance)
                if user and not user:status("dead") then
                    navi_helpers.move_navi(me, user.panel_x, user.panel_y, 0)
                    -- AE2E `0x080BCA56`: calls `AddActorHP` directly (`check_trap = false`), NEVER triggers AntiRecv!
                    user:heal(user.max_hp, false)
                end
            elseif s.stage == 2 and me.timer >= 38 then
                navi_helpers.end_navi(me)
            end
            me:update_sprite_while_dimmed()
        end,
        leave = navi_helpers.leave_standard(),
    },
}

-- =============================================================================
-- 14. BodyGrd (`301`): Dimming ShadowMan rains 18 x 100-damage shurikens!
-- =============================================================================
type BodyGrdState = { hits: number }

local BODYGRD_CTRL = new.kind {
    id = "pa/bodygrd-controller",
    pool = "effect",
    state = { hits = "u8" },
    update = navi_helpers.navi_phases {
        name = "BodyGrd",
        appear = navi_helpers.appear_standard(SPR.shadoman, false),
        effect = function(me: Object)
            local s = me.state :: BodyGrdState
            if me.phase_init == 0 then
                s.hits = 0
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer > 0 then
                me.timer -= 1
                me:update_sprite_while_dimmed()
                return
            end
            s.hits += 1
            local tx, ty = shuriken.target_enemy(me)
            if not tx or not ty then
                tx, ty = navi_helpers.enemy_target(me.alliance)
            end
            navi_helpers.dim_hitbox(me, {
                panel_x = tx,
                panel_y = ty,
                element = 0,
                z = 0,
                region = regions.single,
                hit_effect = sparks.plain,
                target = collision.hits_navis,
                self_type = collision.piercing_slash_break,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = if s.hits >= 18 then 3 else 0,
            })
            local cx, cy = field.center(tx, ty)
            navi_helpers.dim_effect(Vec3.new(cx, cy, 0x0C_0000), FX.hero_slash, me.alliance)
            battle.play_sound(SFX.throw)
            if s.hits >= 18 then
                navi_helpers.end_navi(me)
            else
                me.timer = 5
            end
            me:update_sprite_while_dimmed()
        end,
        leave = navi_helpers.leave_standard(),
    },
}

-- =============================================================================
-- 15. 2xHero (`302`): Dimming MegaMan + ProtoMan unleash 8 x 70-damage
--     area-wide piercing sword slashes across the enemy field!
-- =============================================================================
type HeroState = { hits: number }

local HERO_CTRL = new.kind {
    id = "pa/2xhero-controller",
    pool = "effect",
    state = { hits = "u8" },
    update = navi_helpers.navi_phases {
        name = "2xHero",
        no_anti_navi = true,
        user_stays = true,
        appear = navi_helpers.appear_standard(SPR.protoman, true),
        effect = function(me: Object)
            local s = me.state :: HeroState
            if me.phase_init == 0 then
                s.hits = 0
                me.timer = 0
                battle.play_sound(SFX.charged)
                me.phase_init = 4
            end
            if me.timer > 0 then
                me.timer -= 1
                me:update_sprite_while_dimmed()
                return
            end
            s.hits += 1
            local side = me.alliance
            local area = regions.other_area[side]
            navi_helpers.dim_hitbox(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 0,
                z = 0,
                region = area,
                hit_effect = sparks.shock,
                target = collision.hits_navis,
                self_type = collision.piercing_slash_break,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = if s.hits >= 8 then 3 else 0,
            })
            local tx, ty = navi_helpers.enemy_target(side)
            local cx, cy = field.center(tx, ty)
            navi_helpers.dim_effect(Vec3.new(cx, cy, 0x10_0000), FX.hero_slash, side)
            battle.play_sound(if s.hits % 2 == 0 then SFX.big_sword else SFX.sword)
            if s.hits >= 8 then
                navi_helpers.end_navi(me)
            else
                me.timer = 10
            end
            me:update_sprite_while_dimmed()
        end,
        leave = navi_helpers.leave_standard(),
    },
}

-- =============================================================================
-- 16. Darkness (`303`): Dimming Bass + Gospel strip ALL enemy Barriers/Auras
--     and annihilate the entire enemy area for 3000 damage!
-- =============================================================================
type DarknessState = { stage: number }

local DARKNESS_CTRL = new.kind {
    id = "pa/darkness-controller",
    pool = "effect",
    state = { stage = "u8" },
    update = navi_helpers.navi_phases {
        name = "Darkness",
        no_anti_navi = true,
        appear = navi_helpers.appear_standard(SPR.bass, false),
        effect = function(me: Object)
            local s = me.state :: DarknessState
            if me.phase_init == 0 then
                s.stage = 0
                me.timer = 0
                navi_helpers.dim_effect(me.pos, FX.charge, me.alliance)
                battle.play_sound(SFX.charged)
                me.phase_init = 4
            end
            me.timer += 1
            if s.stage == 0 and me.timer == 14 then
                s.stage = 1
                -- Strip every enemy barrier and LifeAura first!
                navi_helpers.strip_enemy_barriers(me.alliance)
                me.sprite:load(SPR.gospel)
                me.sprite.shadow = "with_sprite"
                me.sprite:set_flip(bit32.bxor(me.alliance, 1))
                me.anim, me.anim_loaded = 0, 0xFF
                battle.play_sound(SFX.appear)
            elseif s.stage == 1 and me.timer == 26 then
                s.stage = 2
                local side = me.alliance
                local area = regions.other_area[side]
                local dmg = if me.damage > 0 then me.damage else 3000
                navi_helpers.dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = area,
                    hit_effect = sparks.blast,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = dmg,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(me.panel_x, me.panel_y, area, side, FX.blast, 0)
                battle.play_sound(SFX.flame)
                battle.play_sound(SFX.lightning)
                battle.shake_camera(3, 60)
            elseif s.stage == 2 and me.timer >= 52 then
                navi_helpers.end_navi(me)
            end
            me:update_sprite_while_dimmed()
        end,
        leave = navi_helpers.leave_standard(),
    },
}

-- =============================================================================
-- All 32 Program Advance Chip Definitions (`272..=303`)
-- =============================================================================
local chips: { [string]: Chip } = {
    -- -------------------------------------------------------------------------
    -- 8 Zeta 3-Chip Code-Run PAs (`272..279`, `order = 9..16`)
    -- -------------------------------------------------------------------------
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
            { order = 9, code_run = { chip = cannons.cannon, count = 3 } },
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
            { order = 10, code_run = { chip = cannons.hicannon, count = 3 } },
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
            { order = 11, code_run = { chip = cannons["m-cannon"], count = 3 } },
        },
        action = make_zeta_action("z-canon3/action", nil, 3),
    },
    ["h-burst"] = {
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
            { order = 12, code_run = { chip = spreaders.spreader, count = 3 } },
        },
        action = make_burst_action("h-burst/action", 5),
    },
    ["z-ball"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 300,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 13, code_run = { chip = bombs.cannball, count = 3 } },
        },
        action = make_zeta_action("z-ball/action", bombs.cannball, 0),
    },
    ["z-raton1"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 70,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 14, code_run = { chip = ranged.ratton1, count = 3 } },
        },
        action = make_zeta_action("z-raton1/action", ranged.ratton1, 0),
    },
    ["z-raton2"] = {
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
            { order = 15, code_run = { chip = ranged.ratton2, count = 3 } },
        },
        action = make_zeta_action("z-raton2/action", ranged.ratton2, 0),
    },
    ["z-raton3"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 90,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 16, code_run = { chip = ranged.ratton3, count = 3 } },
        },
        action = make_zeta_action("z-raton3/action", ranged.ratton3, 0),
    },

    -- -------------------------------------------------------------------------
    -- 8 Omega 5-Chip Code-Run PAs (`280..287`, `order = 1..8` FIRST!)
    -- -------------------------------------------------------------------------
    ["o-canon1"] = {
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
            { order = 1, code_run = { chip = cannons.cannon, count = 5 } },
        },
        action = make_omega_action("o-canon1/action", nil, 1),
    },
    ["o-canon2"] = {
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
            { order = 2, code_run = { chip = cannons.hicannon, count = 5 } },
        },
        action = make_omega_action("o-canon2/action", nil, 2),
    },
    ["o-canon3"] = {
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
            { order = 3, code_run = { chip = cannons["m-cannon"], count = 5 } },
        },
        action = make_omega_action("o-canon3/action", nil, 3),
    },
    ["m-burst"] = {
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
            { order = 4, code_run = { chip = spreaders.spreader, count = 5 } },
        },
        action = make_burst_action("m-burst/action", 10),
    },
    ["o-ball"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 300,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 5, code_run = { chip = bombs.cannball, count = 5 } },
        },
        action = make_omega_action("o-ball/action", bombs.cannball, 0),
    },
    ["o-raton1"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 70,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 6, code_run = { chip = ranged.ratton1, count = 5 } },
        },
        action = make_omega_action("o-raton1/action", ranged.ratton1, 0),
    },
    ["o-raton2"] = {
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
            { order = 7, code_run = { chip = ranged.ratton2, count = 5 } },
        },
        action = make_omega_action("o-raton2/action", ranged.ratton2, 0),
    },
    ["o-raton3"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 90,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 8, code_run = { chip = ranged.ratton3, count = 5 } },
        },
        action = make_omega_action("o-raton3/action", ranged.ratton3, 0),
    },

    -- -------------------------------------------------------------------------
    -- 16 Multi-Chip Sequence PAs (`288..303`, `order = 17..45`)
    -- -------------------------------------------------------------------------
    arrows = {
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
            { order = 17, sequence = { ranged.doubndl, ranged.tripndl, ranged.quadndl } },
        },
        action = ARROWS_ACTION,
    },
    ultrabmb = {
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
            { order = 18, sequence = { bombs.lilbomb, bombs.crosbomb, bombs.bigbomb } },
        },
        action = ULTRABMB_ACTION,
    },
    lifesrd1 = {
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
            { order = 19, sequence = { blades.sword, blades.wideswrd, blades.longswrd } },
        },
        action = make_lifesrd_action("lifesrd1/action"),
    },
    lifesrd2 = {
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
            { order = 20, sequence = { blades.fireswrd, blades.aquaswrd, blades.elecswrd } },
        },
        action = make_lifesrd_action("lifesrd2/action"),
    },
    lifesrd3 = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 600,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 21, sequence = { blades.fireblde, blades.aquablde, blades.elecblde } },
        },
        action = make_lifesrd_action("lifesrd3/action"),
    },
    punch = {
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
            { order = 22, sequence = { punches.gutpunch, punches.coldpnch, punches.dashatk } },
        },
        action = PUNCH_PA_ACTION,
    },
    curse = {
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
            { order = 23, sequence = { ranged.crsshld1, ranged.crsshld2, ranged.crsshld3 } },
        },
        action = CURSE_ACTION,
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
            { order = 24, sequence = { fields.timebom1, fields.timebom2, fields.timebom3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(TIMEBOM_PLUS_CTRL, user, spec)
        end,
    },
    hvystamp = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 800,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 25, sequence = { waves.quake1, waves.quake2, waves.quake3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(HVYSTAMP_CTRL, user, spec)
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
            { order = 26, sequence = { supports.poismask, supports.poisface, supports.anubis } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(POISPHAR_CTRL, user, spec)
        end,
    },
    gater = {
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
            { order = 27, sequence = { supports.wind, supports.fan, navis.gateman } },
            { order = 28, sequence = { supports.wind, supports.fan, navis.gatemanv2 } },
            { order = 29, sequence = { supports.wind, supports.fan, navis.gatemanv3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(GATER_CTRL, user, spec)
        end,
    },
    gtsshoot = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 400,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 30, sequence = { fields.guard, punches.dashatk, navis.gutsman } },
            { order = 31, sequence = { fields.guard, punches.dashatk, navis.gutsmanv2 } },
            { order = 32, sequence = { fields.guard, punches.dashatk, navis.gutsmanv3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(GTSSHOOT_CTRL, user, spec)
        end,
    },
    bigheart = {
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
            { order = 33, sequence = { supports.holypanl, supports.recov300, navis.roll } },
            { order = 34, sequence = { supports.holypanl, supports.recov300, navis.rollv2 } },
            { order = 35, sequence = { supports.holypanl, supports.recov300, navis.rollv3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(BIGHEART_CTRL, user, spec)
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
            { order = 36, sequence = { bodies.dropdown, bodies.antidmg, navis.shadoman } },
            { order = 37, sequence = { bodies.dropdown, bodies.antidmg, navis.shadomnv2 } },
            { order = 38, sequence = { bodies.dropdown, bodies.antidmg, navis.shadomnv3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(BODYGRD_CTRL, user, spec)
        end,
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
            { order = 39, sequence = { blades.custswrd, blades.varswrd, navis.protoman } },
            { order = 40, sequence = { blades.custswrd, blades.varswrd, navis.protomnv2 } },
            { order = 41, sequence = { blades.custswrd, blades.varswrd, navis.protomnv3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(HERO_CTRL, user, spec)
        end,
    },
    darkness = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = darkness_damage,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 42, sequence = { navis.bassv3, bodies.antinavi, navis.firegspl } },
            { order = 43, sequence = { navis.bassv3, bodies.antinavi, navis.aquagspl } },
            { order = 44, sequence = { navis.bassv3, bodies.antinavi, navis.elecgspl } },
            { order = 45, sequence = { navis.bassv3, bodies.antinavi, navis.woodgspl } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(DARKNESS_CTRL, user, spec)
        end,
    },
}

return chips
