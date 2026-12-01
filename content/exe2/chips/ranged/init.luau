--!strict
-- EXE2 Ranged, Multi-Hit, Homing, Tornado/Twister/Blower, Burner, Spice, Sparker & CrsShld (28 chips):
--   ratton1, ratton2, ratton3, firerat, doubndl, tripndl, quadndl, trident,
--   zapring1, zapring2, zapring3, yo-yo1, yo-yo2, yo-yo3, magbomb1, magbomb2, magbomb3,
--   tornado, twister, blower, burner, spice1, spice2, spice3, sparker,
--   crsshld1, crsshld2, crsshld3.

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local hitbox = require("../lib/hitbox")
local projectile = require("../objects/projectile")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")

local RATTON_SPRITE = asset.sprite("ratton")
local ZAPRING_SPRITE = asset.sprite("zapring")
local TORNADO_SPRITE = asset.sprite("tornado")
local TWISTER_SPRITE = asset.sprite("twister")
local FLAMETHROWER_SPRITE = asset.sprite("flamethrower")
local CRSSHLD_SPRITE = asset.sprite("crsshld")
local SPREADER_SHOT_SPRITE = asset.sprite("spreader-shot")
local BOMB_SPRITE = asset.sprite("bomb")

local RATTON_ARM = attachment.look { sprite = asset.sprite("ratton-arm"), palette = 0 }
local ZAPRING_ARM = attachment.look { sprite = asset.sprite("zapring-arm"), palette = 0 }
local TWISTER_ARM = attachment.look { sprite = TWISTER_SPRITE, palette = 0 }
local FLAME_ARM = attachment.look { sprite = FLAMETHROWER_SPRITE, palette = 0 }

local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 20 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 14 }
local PARA_FX = new.effect { sprite = asset.sprite("paralyze-fx"), anim = 0, palette = 0, steps = 8 }
local MUZZLE_FX = new.effect { sprite = SPREADER_SHOT_SPRITE, anim = 0, palette = 0, steps = 7 }

local BUSTER_SOUND = asset.sound("buster-shot")
local THROW_SOUND = asset.sound("minibomb-throw")
local BLAST_SOUND = asset.sound("hit-bomb")
local ZAPRING_SOUND = asset.sound("zapring")
local TWISTER_SOUND = asset.sound("twister")
local FLAME_SOUND = asset.sound("flamethrower")
local LIGHTNING_SOUND = asset.sound("lightning")
local SHIELD_SOUND = asset.sound("shield")
local CONFUSE_SOUND = asset.sound("confusion")

local PARALYZE_240 = statuses.paralyze
local CONFUSE_180 = statuses.confuse
local IMMOBILIZE_120 = statuses.immobilize

type ActTimer = { timer: number }

-- =============================================================================
-- 1. Ratton1..3 (Chips 57..59) & FireRat (Chip 60)
-- =============================================================================
type RattonState = {
    step_wait: number,
    tick: number,
    turned: boolean,
    dy: number,
}

local RATTON_KIND = new.kind {
    id = "ranged/ratton",
    pool = "attack",
    state = { step_wait = "u8", tick = "u8", turned = "bool", dy = "i8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(RATTON_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local s = me.state :: RattonState
            s.tick = 0
            s.turned = false
            s.dy = 0
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.blast)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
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
            local s = me.state :: RattonState
            s.tick += 1
            if s.tick >= s.step_wait then
                s.tick = 0
                local nx, ny = me.panel_x, me.panel_y
                if not s.turned then
                    local opp_side = bit32.bxor(me.alliance, 1)
                    for _, opp in battle.alive_actors(opp_side) do
                        if opp.panel_x == me.panel_x and opp.panel_y ~= me.panel_y then
                            s.turned = true
                            s.dy = if opp.panel_y > me.panel_y then 1 else -1
                            break
                        end
                    end
                end
                if s.turned then
                    ny += s.dy
                else
                    nx += me.facing
                end
                if not field.valid(nx, ny) or not field.solid(nx, ny) then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x, me.panel_y = nx, ny
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                c.panel_x, c.panel_y = nx, ny
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_ratton_action(id: string, step_wait: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.THROW_LOW)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, RATTON_ARM, "related", 0)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 8 then
                battle.play_sound(THROW_SOUND)
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) and field.solid(sx, me.panel_y) then
                    local r = battle.spawn(RATTON_KIND)
                    if r then
                        r.panel_x, r.panel_y = sx, me.panel_y
                        r.alliance, r.flip = me.alliance, me.flip
                        r.element = 0
                        r:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(r.state :: RattonState).step_wait = step_wait
                    end
                end
            elseif s.timer >= 20 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

-- FireRat: 100-HP ratton obstacle 1 panel ahead; ignites on Fire hit and rushes down row for 200 Fire!
type FireRatState = { ignited: boolean, tick: number, charge_dmg: number }

local FIRERAT_KIND = new.kind {
    id = "ranged/firerat",
    pool = "attack",
    state = { ignited = "bool", tick = "u8", charge_dmg = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(RATTON_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = 1
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.hp, me.max_hp = 100, 100
            me.timer = 1800
            local s = me.state :: FireRatState
            s.ignited = false
            s.tick = 0
            s.charge_dmg = me.damage
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 0)
            me.collision:set_region(regions.single)
            me.collision:present()
            obstacle.register(me, me.alliance, 0)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: FireRatState
            if not s.ignited then
                local fire_dmg = c:element_damage(1)
                me:take_damage(0)
                if fire_dmg > 0 then
                    s.ignited = true
                    s.tick = 0
                    obstacle.unregister(me)
                    me.element = 1
                    me:set_damage_word(int.u32(s.charge_dmg + me.stamina * 0x10000))
                    me:setup_collision(collision.attack, collision.hits_navis, 3)
                    c:set_hit_effect(sparks.fire)
                    c:set_region(regions.single)
                    battle.play_sound(FLAME_SOUND)
                elseif me.hp <= 0 or me.timer <= 1 then
                    c:set_region(nil)
                    obstacle.unregister(me)
                    battle.effect(me.pos, PUFF_FX)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                else
                    me.timer -= 1
                end
                c:present()
                me:update_sprite()
                return
            end

            me:hit_spark()
            if c.hit_flags ~= 0 then
                c:set_region(nil)
                battle.effect(me.pos, BLAST_FX)
                battle.play_sound(BLAST_SOUND)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            s.tick += 1
            if s.tick >= 4 then
                s.tick = 0
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) or not field.solid(nx, me.panel_y) then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                c.panel_x = nx
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local FIRERAT_ACTION = new.action {
    id = "firerat/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ActTimer)
        if me.step_init == 0 then
            me:set_animation(anims.THROW_LOW)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, RATTON_ARM, "related", 0)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 8 then
            battle.play_sound(THROW_SOUND)
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) and field.solid(sx, me.panel_y) then
                local r = battle.spawn(FIRERAT_KIND)
                if r then
                    r.panel_x, r.panel_y = sx, me.panel_y
                    r.alliance, r.flip = me.alliance, me.flip
                    r.element = 1
                    r:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                end
            end
        elseif s.timer >= 20 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 2. DoubNdl / TripNdl / QuadNdl (Chips 53..55) & Trident (Chip 56)
-- =============================================================================
local NEEDLE_SHOT = projectile.variant {
    id = "ranged/needle-shot",
    collision = { is = collision.attack, hits = collision.hits_navis },
    hit_mod = 0,
    element = "null",
    spark = sparks.plain,
}

local TRIDENT_SHOT = projectile.variant {
    id = "ranged/trident-shot",
    collision = { is = collision.attack, hits = collision.hits_navis },
    hit_mod = 3,
    element = "null",
    spark = sparks.impact,
}

type MultiShotState = { timer: number, fired: number }

local function make_needle_action(id: string, count: number): Action
    return new.action {
        id = id,
        state = { timer = "u16", fired = "u8" },
        update = function(me: Object, s: MultiShotState)
            if me.step_init == 0 then
                me:set_animation(anims.buster_shoot(me))
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                s.fired = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.fired < count and s.timer == 3 + s.fired * 6 then
                s.fired += 1
                battle.play_sound(BUSTER_SOUND)
                battle.effect(me.pos, MUZZLE_FX, me.alliance)
                local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local shot_var = if s.fired == count then TRIDENT_SHOT else NEEDLE_SHOT
                projectile.spawn(me, me.panel_x + me.facing, me.panel_y, {
                    variant = shot_var,
                    damage = word,
                    z = int.i32(me.pos.z + 0x14_0000),
                })
            elseif s.timer >= 12 + count * 6 then
                me:exit_attack()
            end
        end,
    }
end

local TRIDENT_ACTION = new.action {
    id = "trident/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ActTimer)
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
            battle.play_sound(BUSTER_SOUND)
            local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            local tx = me.panel_x + me.facing
            for py = 1, 3 do
                if field.valid(tx, py) then
                    projectile.spawn(me, tx, py, {
                        variant = TRIDENT_SHOT,
                        damage = word,
                        z = 0x14_0000,
                    })
                end
            end
        elseif s.timer >= 20 then
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 3. ZapRing1..3 (Chips 65..67): Fast Elec paralyzing ring!
-- =============================================================================
type RingState = { speed_px: number }

local ZAPRING_KIND = new.kind {
    id = "ranged/zapring",
    pool = "attack",
    state = { speed_px = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local z = me.pos.z
            me.visible = true
            local sprite = me.sprite
            sprite:load(ZAPRING_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, z)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.elec)
            me.collision.status_base = PARALYZE_240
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
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: RingState
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * s.speed_px * 0x01_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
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

local function make_zapring_action(id: string, speed_px: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.ZAPRING)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, ZAPRING_ARM, "related", 0)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 2 then
                battle.play_sound(ZAPRING_SOUND)
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local z = int.i32(me.pos.z + 0x18_0000)
                    local o = battle.spawn(ZAPRING_KIND, Vec3.new(0, 0, z))
                    if o then
                        o.panel_x, o.panel_y = sx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = 3
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(o.state :: RingState).speed_px = speed_px
                    end
                end
            elseif s.timer >= 21 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 4. Yo-Yo1..3 (Chips 74..76): Out -> 3-hit spin at x + 3*facing -> Return!
-- =============================================================================
type YoYoState = { stage: number, tick: number, hits: number, max_x: number }

local YOYO_KIND = new.kind {
    id = "ranged/yoyo",
    pool = "attack",
    state = { stage = "u8", tick = "u8", hits = "u8", max_x = "i8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(SPREADER_SHOT_SPRITE)
            sprite.shadow = "with_sprite"
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            local s = me.state :: YoYoState
            s.stage = 0
            s.tick = 0
            s.hits = 0
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.slash, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.shock)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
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
            local s = me.state :: YoYoState
            s.tick += 1
            if s.stage == 0 then
                if s.tick >= 4 then
                    s.tick = 0
                    if me.panel_x == s.max_x or not field.valid(me.panel_x + me.facing, me.panel_y) then
                        s.stage = 1
                    else
                        me.panel_x += me.facing
                        me:set_coordinates_from_panel()
                        me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
                        c.panel_x = me.panel_x
                    end
                end
            elseif s.stage == 1 then
                if s.tick % 6 == 0 then
                    s.hits += 1
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0x10_0000,
                        region = regions.single,
                        hit_effect = sparks.shock,
                        target = collision.hits_navis,
                        self_type = collision.slash,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = if s.hits >= 2 then 3 else 0,
                    })
                    if s.hits >= 2 then
                        s.stage = 2
                        s.tick = 0
                        c:set_region(nil)
                    end
                end
            else
                if s.tick >= 3 then
                    s.tick = 0
                    local nx = me.panel_x - me.facing
                    local owner = me.related1
                    if not field.valid(nx, me.panel_y) or (owner and nx == owner.panel_x) then
                        c:set_region(nil)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    me.panel_x = nx
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
                end
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_yoyo_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.THROW_LOW)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 6 then
                battle.play_sound(THROW_SOUND)
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local y = battle.spawn(YOYO_KIND)
                    if y then
                        y.panel_x, y.panel_y = sx, me.panel_y
                        y.alliance, y.flip = me.alliance, me.flip
                        y.element = 0
                        y.related1 = me
                        y:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(y.state :: YoYoState).max_x = math.clamp(me.panel_x + me.facing * 3, 1, 6)
                    end
                end
            elseif s.timer >= 34 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 5. MagBomb1..3 (Chips 77..79): Thrown Elec bomb 3 panels ahead + Immobilize + Magnet!
-- =============================================================================
type MagBombState = { land_px: number, land_py: number, ticks_left: number, vz: number }

local MAGBOMB_KIND = new.kind {
    id = "ranged/magbomb",
    pool = "attack",
    state = { land_px = "i8", land_py = "i8", ticks_left = "u8", vz = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: MagBombState
            me.visible = true
            local sprite = me.sprite
            sprite:load(BOMB_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            me.anim, me.anim_loaded = 1, 0xFF
            s.ticks_left = 40
            s.vz = 0x02_72EF
            me.vel = Vec3.new(me.facing * 0x03_0000, 0, 0x02_72EF)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: MagBombState
            s.ticks_left -= 1
            if s.ticks_left > 0 then
                s.vz = int.i32(s.vz - 0x2C00)
                local p = me.pos
                local nz = int.i32(p.z + s.vz)
                if nz > 0 then
                    me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, nz)
                    me:update_sprite()
                    return
                end
            end
            local lx, ly = s.land_px, s.land_py
            if field.valid(lx, ly) and field.solid(lx, ly) then
                field.set_type(lx, ly, "magnet")
                hitbox.spawn(me, {
                    panel_x = lx,
                    panel_y = ly,
                    element = 3, -- elec
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.elec,
                    target = collision.hits_navis,
                    self_type = collision.thrown,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                    status = IMMOBILIZE_120,
                })
                local cx, cy = field.center(lx, ly)
                battle.effect(Vec3.new(cx, cy, 0), PARA_FX)
                battle.play_sound(ZAPRING_SOUND)
            end
            me.visible = false
            me:set_lifecycle("destroy")
        else
            me:destroy()
        end
    end,
}

local function make_magbomb_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.BOMB_THROW)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 7 then
                battle.play_sound(THROW_SOUND)
                local p = me.pos
                local origin = Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
                local o = battle.spawn(MAGBOMB_KIND, origin)
                if o then
                    o.panel_x, o.panel_y = me.panel_x, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 3
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    local st = o.state :: MagBombState
                    st.land_px = me.panel_x + me.facing * 3
                    st.land_py = me.panel_y
                end
            elseif s.timer >= 22 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 6. Tornado (61, Null), Twister (62, Wood), Blower (63, Fire):
--    8 rapid hits 2 panels ahead (`hit_mod = 1`, NO wind barrier-pop in EXE2!).
-- =============================================================================
type VortexState = { hits: number, tick: number, style: number }

local VORTEX_KIND = new.kind {
    id = "ranged/vortex",
    pool = "attack",
    state = { hits = "u8", tick = "u8", style = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: VortexState
            s.hits = 0
            s.tick = 0
            me.visible = true
            local sprite = me.sprite
            if s.style == 1 then
                sprite:load(TWISTER_SPRITE)
            elseif s.style == 2 then
                sprite:load(FLAMETHROWER_SPRITE)
            else
                sprite:load(TORNADO_SPRITE)
            end
            sprite.shadow = "with_sprite"
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            battle.play_sound(if s.style == 2 then FLAME_SOUND else TWISTER_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: VortexState
            if s.tick % 4 == 0 and s.hits < 8 then
                s.hits += 1
                hitbox.spawn(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = me.element,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.of_element(me.element),
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 1,
                })
                if s.hits == 5 then
                    battle.play_sound(if s.style == 2 then FLAME_SOUND else TWISTER_SOUND)
                end
            end
            s.tick += 1
            if s.tick >= 32 then
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_vortex_action(id: string, elem: number, style: number): Action
    local arm = if style == 2 then FLAME_ARM else TWISTER_ARM
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.TWISTER_WINDUP)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, arm, "related", 0)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 11 then
                me:set_animation(anims.TWISTER_OPEN)
            elseif s.timer == 12 then
                me:set_animation(anims.TWISTER_HOLD)
                local tx = me.panel_x + me.facing * 2
                if field.valid(tx, me.panel_y) then
                    local o = battle.spawn(VORTEX_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = elem
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(o.state :: VortexState).style = style
                    end
                end
            elseif s.timer == 44 then
                me:set_animation(anims.TWISTER_CLOSE)
            elseif s.timer >= 49 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 7. Burner (Chip 64), Spice1..3 (Chips 68..70), Sparker (Chip 253)
-- =============================================================================
local BURNER_ACTION = new.action {
    id = "burner/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ActTimer)
        if me.step_init == 0 then
            me:set_animation(anims.FLAMETHROWER)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, FLAME_ARM, "related", 0)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 10 then
            me:set_animation(anims.FLAMETHROWER_HOLD)
            battle.play_sound(FLAME_SOUND)
            local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            local tx = me.panel_x + me.facing
            if field.valid(tx, me.panel_y) then
                hitbox.spawn(me, {
                    panel_x = tx,
                    panel_y = me.panel_y,
                    element = 1, -- fire
                    z = 0,
                    region = regions.line,
                    hit_effect = sparks.fire,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = bit32.band(word, 0xFFFF),
                    stamina = bit32.rshift(word, 16),
                    hit_mod = 3,
                })
                battle.region_effects(tx, me.panel_y, regions.line, me.alliance, BLAST_FX, 0)
            end
        elseif s.timer >= 32 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

local function make_spice_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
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
                battle.play_sound(CONFUSE_SOUND)
                local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local dmg = bit32.band(word, 0xFFFF)
                local stam = bit32.rshift(word, 16)
                local opp_side = bit32.bxor(me.alliance, 1)
                local any_grass = false
                for py = 1, 3 do
                    for px = 1, 6 do
                        local p = field.panel(px, py)
                        if p and p.kind == "grass" and p.alliance == opp_side then
                            any_grass = true
                            hitbox.spawn(me, {
                                panel_x = px,
                                panel_y = py,
                                element = 4,
                                z = 0,
                                region = regions.single,
                                hit_effect = sparks.wood,
                                target = collision.hits_navis,
                                self_type = collision.attack,
                                damage = dmg,
                                stamina = stam,
                                hit_mod = 3,
                                status = CONFUSE_180,
                            })
                            local cx, cy = field.center(px, py)
                            battle.effect(Vec3.new(cx, cy, 0), PUFF_FX)
                        end
                    end
                end
                if not any_grass then
                    local tx = me.panel_x + me.facing
                    if field.valid(tx, me.panel_y) then
                        hitbox.spawn(me, {
                            panel_x = tx,
                            panel_y = me.panel_y,
                            element = 4,
                            z = 0,
                            region = regions.wide,
                            hit_effect = sparks.wood,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = dmg,
                            stamina = stam,
                            hit_mod = 3,
                            status = CONFUSE_180,
                        })
                        battle.region_effects(tx, me.panel_y, regions.wide, me.alliance, PUFF_FX, 0)
                    end
                end
            elseif s.timer >= 26 then
                me:exit_attack()
            end
        end,
    }
end

local SPARKER_ACTION = new.action {
    id = "sparker/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ActTimer)
        if me.step_init == 0 then
            me:set_animation(anims.ZAPRING)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, ZAPRING_ARM, "related", 0)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 8 then
            battle.play_sound(LIGHTNING_SOUND)
            local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            local area = regions.other_area[me.alliance]
            hitbox.spawn(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 3, -- elec
                z = 0,
                region = area,
                hit_effect = sparks.elec,
                target = collision.hits_navis,
                self_type = collision.attack,
                damage = bit32.band(word, 0xFFFF),
                stamina = bit32.rshift(word, 16),
                hit_mod = 3,
                status = PARALYZE_240,
            })
            battle.region_effects(me.panel_x, me.panel_y, area, me.alliance, PARA_FX, 0)
            battle.palette_flash(0, 4, false, false)
        elseif s.timer >= 28 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 8. CrsShld1..3 (Chips 85..87): Guard shield counter-bites down row on hit!
-- =============================================================================
type CrsBiteState = { tick: number }

local CRSSHLD_BITE_KIND = new.kind {
    id = "ranged/crsshld-bite",
    pool = "attack",
    state = { tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(CRSSHLD_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x0C_0000)
            ;(me.state :: CrsBiteState).tick = 0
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
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0A_0000), p.y, p.z)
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

type CrsActState = { timer: number, bit: boolean }

local CRSSHLD_LOOK = attachment.look { sprite = CRSSHLD_SPRITE, palette = 0 }

local function make_crsshld_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16", bit = "bool" },
        update = function(me: Object, s: CrsActState)
            if me.step_init == 0 then
                me:set_animation(anims.idle(me))
                me:set_status("guard", true)
                me:set_status("using_action", true)
                attachment.attach(me, CRSSHLD_LOOK, "related", 0)
                battle.play_sound(SHIELD_SOUND)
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
                    local b = battle.spawn(CRSSHLD_BITE_KIND)
                    if b then
                        b.panel_x, b.panel_y = sx, me.panel_y
                        b.alliance, b.flip = me.alliance, me.flip
                        b.element = 0
                        b:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    end
                end
                s.timer = 26
            end
            if s.timer >= 36 then
                me.related1 = nil
                me:set_status("guard", false)
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- Chip Definitions (28 chips)
-- =============================================================================
local ratton1: Chip = {
    action = make_ratton_action("ratton1/action", 12),
    codes = { "H", "I", "J", "K", "L", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 26,
    damage = 70,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local ratton2: Chip = {
    action = make_ratton_action("ratton2/action", 9),
    codes = { "J", "K", "L", "M", "N", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 32,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local ratton3: Chip = {
    action = make_ratton_action("ratton3/action", 6),
    codes = { "L", "M", "N", "O", "P", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 38,
    damage = 90,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local firerat: Chip = {
    action = FIRERAT_ACTION,
    codes = { "B", "F", "G", "H", "R", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 3,
    mb = 30,
    damage = 200,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local doubndl: Chip = {
    action = make_needle_action("doubndl/action", 2),
    codes = { "A", "C", "F", "I", "J", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 18,
    damage = 50,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local tripndl: Chip = {
    action = make_needle_action("tripndl/action", 3),
    codes = { "C", "I", "M", "T", "V", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 50,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local quadndl: Chip = {
    action = make_needle_action("quadndl/action", 4),
    codes = { "C", "H", "I", "P", "U", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 30,
    damage = 50,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local trident: Chip = {
    action = TRIDENT_ACTION,
    codes = { "E", "I", "K", "O", "T", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 30,
    damage = 60,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local zapring1: Chip = {
    action = make_zapring_action("zapring1/action", 10),
    codes = { "A", "M", "P", "Q", "W", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 0,
    mb = 12,
    damage = 20,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local zapring2: Chip = {
    action = make_zapring_action("zapring2/action", 14),
    codes = { "B", "G", "N", "R", "S", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 1,
    mb = 16,
    damage = 30,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local zapring3: Chip = {
    action = make_zapring_action("zapring3/action", 18),
    codes = { "C", "E", "O", "T", "Z", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 20,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local yo_yo1: Chip = {
    action = make_yoyo_action("yo-yo1/action"),
    codes = { "C", "E", "R", "T", "V", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 0,
    mb = 36,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local yo_yo2: Chip = {
    action = make_yoyo_action("yo-yo2/action"),
    codes = { "A", "G", "J", "K", "N", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 1,
    mb = 40,
    damage = 50,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local yo_yo3: Chip = {
    action = make_yoyo_action("yo-yo3/action"),
    codes = { "D", "I", "M", "S", "Y", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 44,
    damage = 60,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local magbomb1: Chip = {
    action = make_magbomb_action("magbomb1/action"),
    codes = { "F", "G", "J", "M", "N", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 0,
    mb = 10,
    damage = 80,
    hit_param = 0,
    lockout = 30,
    flags = { "has_damage", "standard_library", "library" },
}

local magbomb2: Chip = {
    action = make_magbomb_action("magbomb2/action"),
    codes = { "B", "D", "I", "R", "T", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 1,
    mb = 14,
    damage = 100,
    hit_param = 0,
    lockout = 30,
    flags = { "has_damage", "standard_library", "library" },
}

local magbomb3: Chip = {
    action = make_magbomb_action("magbomb3/action"),
    codes = { "H", "K", "O", "Q", "S", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 18,
    damage = 120,
    hit_param = 0,
    lockout = 30,
    flags = { "has_damage", "standard_library", "library" },
}

local tornado: Chip = {
    action = make_vortex_action("tornado/action", 0, 0),
    codes = { "E", "J", "L", "M", "Q", "*" },
    element = "null",
    family = "wind",
    class = "standard",
    rarity = 3,
    mb = 22,
    damage = 20,
    hit_param = 0,
    lockout = 8,
    flags = { "has_damage", "standard_library", "library" },
}

local twister: Chip = {
    action = make_vortex_action("twister/action", 4, 1),
    codes = { "N", "O", "T", "U", "Y", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 2,
    mb = 22,
    damage = 20,
    hit_param = 0,
    lockout = 8,
    flags = { "has_damage", "standard_library", "library" },
}

local blower: Chip = {
    action = make_vortex_action("blower/action", 1, 2),
    codes = { "P", "R", "T", "W", "Z", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 2,
    mb = 22,
    damage = 20,
    hit_param = 0,
    lockout = 8,
    flags = { "has_damage", "standard_library", "library" },
}

local burner: Chip = {
    action = BURNER_ACTION,
    codes = { "A", "B", "F", "L", "S", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 2,
    mb = 28,
    damage = 150,
    hit_param = 0,
    lockout = 30,
    flags = { "has_damage", "standard_library", "library" },
}

local spice1: Chip = {
    action = make_spice_action("spice1/action"),
    codes = { "A", "C", "G", "Q", "T", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 0,
    mb = 14,
    damage = 100,
    hit_param = 0,
    lockout = 20,
    flags = { "has_damage", "standard_library", "library" },
}

local spice2: Chip = {
    action = make_spice_action("spice2/action"),
    codes = { "B", "E", "H", "J", "N", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 1,
    mb = 28,
    damage = 120,
    hit_param = 0,
    lockout = 20,
    flags = { "has_damage", "standard_library", "library" },
}

local spice3: Chip = {
    action = make_spice_action("spice3/action"),
    codes = { "D", "K", "M", "P", "Q", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 2,
    mb = 42,
    damage = 140,
    hit_param = 0,
    lockout = 20,
    flags = { "has_damage", "standard_library", "library" },
}

local sparker: Chip = {
    action = SPARKER_ACTION,
    codes = { "C", "E", "G", "K", "V", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 4,
    mb = 48,
    damage = 100,
    hit_param = 0,
    lockout = 30,
    flags = { "has_damage", "standard_library", "library" },
}

local crsshld1: Chip = {
    action = make_crsshld_action("crsshld1/action"),
    codes = { "A", "O", "P", "S", "Z", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 18,
    damage = 130,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local crsshld2: Chip = {
    action = make_crsshld_action("crsshld2/action"),
    codes = { "A", "O", "P", "T", "V", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 170,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local crsshld3: Chip = {
    action = make_crsshld_action("crsshld3/action"),
    codes = { "A", "O", "P", "U", "W", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 210,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

return {
    ratton1 = ratton1,
    ratton2 = ratton2,
    ratton3 = ratton3,
    firerat = firerat,
    doubndl = doubndl,
    tripndl = tripndl,
    quadndl = quadndl,
    trident = trident,
    zapring1 = zapring1,
    zapring2 = zapring2,
    zapring3 = zapring3,
    ["yo-yo1"] = yo_yo1,
    ["yo-yo2"] = yo_yo2,
    ["yo-yo3"] = yo_yo3,
    magbomb1 = magbomb1,
    magbomb2 = magbomb2,
    magbomb3 = magbomb3,
    tornado = tornado,
    twister = twister,
    blower = blower,
    burner = burner,
    spice1 = spice1,
    spice2 = spice2,
    spice3 = spice3,
    sparker = sparker,
    crsshld1 = crsshld1,
    crsshld2 = crsshld2,
    crsshld3 = crsshld3,
}
