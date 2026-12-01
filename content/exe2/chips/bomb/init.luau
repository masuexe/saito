--!strict
-- EXE2 Bombs, Prism, BlkBomb, TreeBom1..3, and Elemental Balls:
--   minibomb, lilbomb, crosbomb, bigbomb, cannball, wrecker, freezbom,
--   blkbomb, treebom1, treebom2, treebom3, prism (AE2E single-burst rule!),
--   aquaball, elecball, heatball.

local anims = require("../lib/anims")
local api = require("../rules/api")
local attachment = require("../objects/attachment")
local bombs = require("../lib/bombs")
local collision = require("../rules/collision")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")

local BOMB_SPRITE = asset.sprite("bomb")
local BLKBOMB_SPRITE = asset.sprite("blkbomb")
local PRISM_SPRITE = asset.sprite("prism")
local BUBBLE_SPRITE = asset.sprite("bubble-status")

local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 29 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local PRISM_SPARK_FX = new.effect { sprite = asset.sprite("spreader-burst"), anim = 0, palette = 0, steps = 12 }

local THROW_SOUND = asset.sound("minibomb-throw")
local BLAST_SOUND = asset.sound("hit-bomb")
local CRACK_SOUND = asset.sound("panel-crack")
local FREEZE_SOUND = asset.sound("freeze")
local PRISM_SOUND = asset.sound("spreader")

local SOLID_PANEL = 0x10
local OCCUPIED_PANEL = 0x3F880080

-- =============================================================================
-- 1. Standard Thrown Bombs: MiniBomb (1x1), LilBomb (1x3), CrosBomb (+), BigBomb (3x3)
-- =============================================================================
local function bomb_variant(region: Region, hit_mod: number): BombVariant
    return bombs.variant {
        collision = {
            is = collision.attack,
            hits = collision.hits_navis,
        },
        hit_mod = hit_mod,
        palette = 0,
        anim = 1,
        blast = region,
    }
end

local MINI_VAR = bomb_variant(regions.single, 3)
local LIL_VAR = bomb_variant(regions.wide, 3)
local CROSS_VAR = bomb_variant(regions.plus, 3)
local BIG_VAR = bomb_variant(regions.square, 3)

type ThrowActState = { timer: number }

local function make_bomb_throw_action(id: string, variant: BombVariant): Action
    local thrower = bombs.thrower(variant)
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ThrowActState)
            if me.step_init == 0 then
                me:set_animation(anims.BOMB_THROW)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, bombs.held, "related", 0)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 7 then
                battle.play_sound(THROW_SOUND)
            elseif s.timer == 9 then
                me.related1 = nil
                local p = me.pos
                local origin = Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                thrower.throw(me, origin, damage)
            elseif s.timer >= 22 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 2. Ballistic Heavy / Freeze Bombs: CannBall (also Z-Ball / O-Ball 300!), Wrecker, FreezBom
-- =============================================================================
local BALL_SPEED_X = 0x02_C000
local BALL_INIT_VZ = 0x02_72EF
local BALL_GRAVITY = -0x2800
local BALL_FLIGHT_TICKS = 45

type BallisticState = {
    land_px: number,
    land_py: number,
    ticks_left: number,
    vz: number,
    mode: number, -- 0 = cannball (break_panel), 1 = wrecker (crack/break), 2 = freezbom (aqua + 90f freeze)
}

local FREEZE_90 = statuses.freeze

local BALLISTIC_KIND = new.kind {
    id = "bomb/cannball",
    pool = "attack",
    state = {
        land_px = "i8",
        land_py = "i8",
        ticks_left = "u8",
        vz = "i32",
        mode = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: BallisticState
            me.visible = true
            local sprite = me.sprite
            sprite:load(if s.mode == 2 then BUBBLE_SPRITE else BOMB_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            me.anim, me.anim_loaded = if s.mode == 2 then 0 else 1, 0xFF
            s.ticks_left = BALL_FLIGHT_TICKS
            s.vz = BALL_INIT_VZ
            me.vel = Vec3.new(me.facing * BALL_SPEED_X, 0, BALL_INIT_VZ)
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
            local s = me.state :: BallisticState
            s.ticks_left -= 1
            if s.ticks_left > 0 then
                local vz = int.i32(s.vz + BALL_GRAVITY)
                s.vz = vz
                local p = me.pos
                local nz = int.i32(p.z + vz)
                if nz > 0 then
                    me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, nz)
                    me:update_sprite()
                    return
                end
            end
            local lx, ly = s.land_px, s.land_py
            local end_x = (40 * lx - 140) * 0x10000
            local end_y = (24 * ly - 20) * 0x10000
            me.pos = Vec3.new(end_x, end_y, 0)
            if field.valid(lx, ly) and field.solid(lx, ly) then
                if s.mode == 2 then
                    hitbox.spawn(me, {
                        panel_x = lx,
                        panel_y = ly,
                        element = 2, -- aqua
                        z = 0,
                        region = regions.plus,
                        hit_effect = sparks.aqua,
                        target = collision.hits_navis,
                        self_type = collision.thrown,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                        status = FREEZE_90,
                    })
                    battle.region_effects(lx, ly, regions.plus, me.alliance, PUFF_FX, 0)
                    battle.play_sound(FREEZE_SOUND)
                else
                    battle.hitbox(me, {
                        panel_x = lx,
                        panel_y = ly,
                        element = 0,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.breaking,
                        target = collision.hits_navis,
                        self_type = collision.thrown_break,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    if s.mode == 0 then
                        field.break_panel(lx, ly, nil)
                    else
                        field.crack(lx, ly)
                    end
                    battle.play_sound(CRACK_SOUND)
                end
            end
            battle.effect(Vec3.new(end_x, end_y, 0), PUFF_FX)
            me.visible = false
            me:set_lifecycle("destroy")
        else
            me:destroy()
        end
    end,
}

local function make_ballistic_action(id: string, mode: number, zeta_override_dmg: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ThrowActState)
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
                local origin = Vec3.new(int.i32(p.x - me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
                local cb = battle.spawn(BALLISTIC_KIND, origin)
                if cb then
                    cb.panel_x, cb.panel_y = me.panel_x, me.panel_y
                    cb.alliance, cb.flip = me.alliance, me.flip
                    local base_dmg = me.attack_damage
                    if zeta_override_dmg > 0 and api.state(me.alliance).zeta_ticks > 0 and base_dmg < zeta_override_dmg then
                        base_dmg = zeta_override_dmg
                    end
                    cb.element = if mode == 2 then 2 else 0
                    cb:set_damage_word(int.u32(base_dmg + me.hit_param * 0x10000 + me.extra))
                    local cbs = cb.state :: BallisticState
                    cbs.land_px = me.panel_x + me.facing * 3
                    cbs.land_py = me.panel_y
                    cbs.mode = mode
                end
            elseif s.timer >= 22 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 3. Prism (`prism`, Chip 145) + TreeBom1..3 (`treebom1..3`, Chips 20..22):
--    AE2E Official Rule: `treebom` hitting `prism` triggers 1 single 3x3 Wood
--    splash burst and vanishes immediately (NO infinite Prism Combo!).
-- =============================================================================
type PrismState = {
    land_px: number,
    land_py: number,
    ticks_left: number,
    vz: number,
    landed: boolean,
    cooldown: number,
}

local PRISM_KIND: Kind
PRISM_KIND = new.kind {
    id = "bomb/prism",
    pool = "attack",
    state = {
        land_px = "i8",
        land_py = "i8",
        ticks_left = "u8",
        vz = "i32",
        landed = "bool",
        cooldown = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: PrismState
            me.visible = true
            local sprite = me.sprite
            sprite:load(PRISM_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = 0
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks_left = BALL_FLIGHT_TICKS
            s.vz = BALL_INIT_VZ
            s.landed = false
            s.cooldown = 0
            me.vel = Vec3.new(me.facing * BALL_SPEED_X, 0, BALL_INIT_VZ)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                if me.has_collision then
                    me.collision:set_region(nil)
                end
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: PrismState
            if not s.landed then
                if battle.dimmed() then
                    return
                end
                s.ticks_left -= 1
                if s.ticks_left > 0 then
                    local vz = int.i32(s.vz + BALL_GRAVITY)
                    s.vz = vz
                    local p = me.pos
                    local nz = int.i32(p.z + vz)
                    if nz > 0 then
                        me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, nz)
                        me:update_sprite()
                        return
                    end
                end
                local lx, ly = s.land_px, s.land_py
                if not field.valid(lx, ly) or not field.check(lx, ly, SOLID_PANEL, OCCUPIED_PANEL) then
                    local end_x = (40 * lx - 140) * 0x10000
                    local end_y = (24 * ly - 20) * 0x10000
                    battle.effect(Vec3.new(end_x, end_y, 0), PUFF_FX)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x, me.panel_y = lx, ly
                me.future_panel_x, me.future_panel_y = lx, ly
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me.hp, me.max_hp = 140, 140
                me.timer = 6000
                if not me:create_collision() then
                    me:free()
                    return
                end
                me:setup_collision(collision.neutral_object, collision.everything, 3)
                me.collision:set_region(regions.single)
                me.collision:present()
                obstacle.register(me, me.alliance, 0)
                s.landed = true
                me:update_sprite()
                return
            end

            -- Landed Prism obstacle: relays incoming hits into a 3x3 ring splash!
            me.sprite.white = false
            local c = me.collision
            c:remove()
            local prev_hp = me.hp
            local hit_list = c:hit_by()
            me:take_damage(0)
            me:hit_spark()
            local took = prev_hp - me.hp
            if s.cooldown > 0 then
                s.cooldown -= 1
            end
            if took > 0 and s.cooldown == 0 then
                s.cooldown = 2
                local relay_elem = 0
                local relay_side = me.alliance
                if #hit_list > 0 then
                    relay_elem = bit32.band(hit_list[1].element, 0x07)
                    relay_side = hit_list[1].alliance
                end
                local orig_side = me.alliance
                me.alliance = relay_side
                hitbox.spawn(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = relay_elem,
                    z = 0,
                    region = regions.ring,
                    hit_effect = sparks.of_element(relay_elem),
                    target = collision.hits_both_sides,
                    self_type = collision.attack,
                    damage = took,
                    stamina = 0,
                    hit_mod = 0,
                })
                battle.region_effects(me.panel_x, me.panel_y, regions.ring, relay_side, PRISM_SPARK_FX, 0)
                battle.play_sound(PRISM_SOUND)
                me.alliance = orig_side
            end
            if me.hp <= 0 or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                obstacle.unregister(me)
                battle.effect(me.pos, PUFF_FX)
                me.visible = false
                me:set_lifecycle("destroy")
                return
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

local function prism_at(px: number, py: number): Object?
    for _, o in battle.objects_of(PRISM_KIND) do
        if o.active and o.panel_x == px and o.panel_y == py and (o.state :: PrismState).landed then
            return o
        end
    end
    return nil
end

type TreeBomState = {
    land_px: number,
    land_py: number,
    ticks_left: number,
    vz: number,
    planted: boolean,
    fuse: number,
}

local TREEBOM_KIND = new.kind {
    id = "bomb/treebom",
    pool = "attack",
    state = {
        land_px = "i8",
        land_py = "i8",
        ticks_left = "u8",
        vz = "i32",
        planted = "bool",
        fuse = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: TreeBomState
            me.visible = true
            local sprite = me.sprite
            sprite:load(BOMB_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            me.anim, me.anim_loaded = 1, 0xFF
            s.ticks_left = BALL_FLIGHT_TICKS
            s.vz = BALL_INIT_VZ
            s.planted = false
            s.fuse = 20
            me.vel = Vec3.new(me.facing * BALL_SPEED_X, 0, BALL_INIT_VZ)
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
            local s = me.state :: TreeBomState
            if not s.planted then
                s.ticks_left -= 1
                if s.ticks_left > 0 then
                    local vz = int.i32(s.vz + BALL_GRAVITY)
                    s.vz = vz
                    local p = me.pos
                    local nz = int.i32(p.z + vz)
                    if nz > 0 then
                        me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, nz)
                        me:update_sprite()
                        return
                    end
                end
                local lx, ly = s.land_px, s.land_py
                if not field.valid(lx, ly) or not field.solid(lx, ly) then
                    local end_x = (40 * lx - 140) * 0x10000
                    local end_y = (24 * ly - 20) * 0x10000
                    battle.effect(Vec3.new(end_x, end_y, 0), PUFF_FX)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x, me.panel_y = lx, ly
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)

                -- AE2E / Official Rule: hitting a Prism triggers ONE single 3x3 splash burst and vanishes!
                if prism_at(lx, ly) ~= nil then
                    hitbox.spawn(me, {
                        panel_x = lx,
                        panel_y = ly,
                        element = 4, -- wood
                        z = 0,
                        region = regions.ring,
                        hit_effect = sparks.wood,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.region_effects(lx, ly, regions.square, me.alliance, PRISM_SPARK_FX, 0)
                    battle.play_sound(PRISM_SOUND)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end

                -- Direct hit if occupied by an actor; otherwise plant seed and erupt after 20f.
                if not field.check(lx, ly, SOLID_PANEL, OCCUPIED_PANEL) then
                    hitbox.spawn(me, {
                        panel_x = lx,
                        panel_y = ly,
                        element = 4,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.wood,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.effect(me.pos, BLAST_FX)
                    battle.play_sound(BLAST_SOUND)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end

                s.planted = true
                s.fuse = 20
                me:update_sprite()
                return
            end

            if not field.solid(me.panel_x, me.panel_y) then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            s.fuse -= 1
            field.highlight(me.panel_x, me.panel_y)
            if s.fuse == 0 then
                hitbox.spawn(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 4, -- wood
                    z = 0,
                    region = regions.plus,
                    hit_effect = sparks.wood,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(me.panel_x, me.panel_y, regions.plus, me.alliance, PUFF_FX, 0)
                battle.play_sound(BLAST_SOUND)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_spawn_throw_action(id: string, kind: Kind, element: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ThrowActState)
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
                local origin = Vec3.new(int.i32(p.x - me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
                local o = battle.spawn(kind, origin)
                if o then
                    o.panel_x, o.panel_y = me.panel_x, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = element
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    local st = o.state :: { land_px: number, land_py: number }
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
-- 4. BlkBomb (`blkbomb`, Chip 255): Fire-detonated 100-HP obstacle blasting area!
-- =============================================================================
type BlkBombState = {
    land_px: number,
    land_py: number,
    ticks_left: number,
    vz: number,
    landed: boolean,
    blast_dmg: number,
}

local BLKBOMB_KIND = new.kind {
    id = "bomb/blkbomb",
    pool = "attack",
    state = {
        land_px = "i8",
        land_py = "i8",
        ticks_left = "u8",
        vz = "i32",
        landed = "bool",
        blast_dmg = "u16",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: BlkBombState
            me.visible = true
            local sprite = me.sprite
            sprite:load(BLKBOMB_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = 0
            me.anim, me.anim_loaded = 0, 0xFF
            s.blast_dmg = me.damage
            s.ticks_left = BALL_FLIGHT_TICKS
            s.vz = BALL_INIT_VZ
            s.landed = false
            me.vel = Vec3.new(me.facing * BALL_SPEED_X, 0, BALL_INIT_VZ)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                if me.has_collision then
                    me.collision:set_region(nil)
                end
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: BlkBombState
            if not s.landed then
                if battle.dimmed() then
                    return
                end
                s.ticks_left -= 1
                if s.ticks_left > 0 then
                    local vz = int.i32(s.vz + BALL_GRAVITY)
                    s.vz = vz
                    local p = me.pos
                    local nz = int.i32(p.z + vz)
                    if nz > 0 then
                        me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, nz)
                        me:update_sprite()
                        return
                    end
                end
                local lx, ly = s.land_px, s.land_py
                if not field.valid(lx, ly) or not field.solid(lx, ly) then
                    local end_x = (40 * lx - 140) * 0x10000
                    local end_y = (24 * ly - 20) * 0x10000
                    battle.effect(Vec3.new(end_x, end_y, 0), PUFF_FX)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x, me.panel_y = lx, ly
                me.future_panel_x, me.future_panel_y = lx, ly
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                if not field.check(lx, ly, SOLID_PANEL, OCCUPIED_PANEL) then
                    -- Direct impact deals 100 Null Break damage!
                    hitbox.spawn(me, {
                        panel_x = lx,
                        panel_y = ly,
                        element = 0,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.breaking,
                        target = collision.hits_navis,
                        self_type = collision.thrown_break,
                        damage = 100,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.effect(me.pos, PUFF_FX)
                    battle.play_sound(CRACK_SOUND)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.hp, me.max_hp = 100, 100
                me.timer = 6000
                if not me:create_collision() then
                    me:free()
                    return
                end
                me:setup_collision(collision.neutral_object, collision.everything, 3)
                me.collision:set_region(regions.single)
                me.collision:present()
                obstacle.register(me, me.alliance, 0)
                s.landed = true
                me:update_sprite()
                return
            end

            local c = me.collision
            c:remove()
            local fire_dmg = c:element_damage(1)
            me:take_damage(0)
            me:hit_spark()
            if fire_dmg > 0 then
                -- Ignited by Fire: blasts all panels of whichever side's area BlkBomb stands on!
                local pnl = field.panel(me.panel_x, me.panel_y)
                local target_side = if pnl then pnl.alliance else bit32.bxor(me.alliance, 1)
                local atk_side = bit32.bxor(target_side, 1)
                me.alliance = atk_side
                local area = regions.other_area[atk_side]
                hitbox.spawn(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 1, -- fire
                    z = 0,
                    region = area,
                    hit_effect = sparks.fire,
                    target = collision.hits_both_sides,
                    self_type = collision.attack,
                    damage = s.blast_dmg,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(me.panel_x, me.panel_y, area, atk_side, BLAST_FX, 0)
                battle.play_sound(BLAST_SOUND)
                battle.shake_camera(1, 30)
                c:set_region(nil)
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if me.hp <= 0 or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                obstacle.unregister(me)
                battle.effect(me.pos, PUFF_FX)
                me.visible = false
                me:set_lifecycle("destroy")
                return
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
-- 5. AquaBall / ElecBall / HeatBall (Chips 100..102): Chargeable elemental orbs
-- =============================================================================
type ElemBallState = {
    charge_ticks: number,
    flying: boolean,
}

local ELEMBALL_KIND = new.kind {
    id = "bomb/elemball",
    pool = "attack",
    state = {
        charge_ticks = "u16",
        flying = "bool",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: ElemBallState
            me.visible = true
            local sprite = me.sprite
            sprite:load(BUBBLE_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            me.hp, me.max_hp = 500, 500
            s.charge_ticks = 120
            s.flying = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 0)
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
            local s = me.state :: ElemBallState
            if not s.flying then
                local prev_hp = me.hp
                me:take_damage(1)
                local absorbed = prev_hp - me.hp
                if absorbed > 0 or c.hit_flags ~= 0 then
                    me.hp = 500
                    local boosted = math.min(200, me.damage + 20)
                    me:set_damage_word(int.u32(boosted + me.stamina * 0x10000))
                end
                s.charge_ticks -= 1
                if s.charge_ticks == 0 then
                    s.flying = true
                    me:setup_collision(collision.attack, collision.hits_navis, 3)
                    c:set_hit_effect(sparks.of_element(me.element))
                    c:set_region(regions.single)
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
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x08_0000), p.y, p.z)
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

local function make_elemball_action(id: string, element: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ThrowActState)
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
                battle.play_sound(THROW_SOUND)
                local tx = me.panel_x + me.facing
                if field.valid(tx, me.panel_y) then
                    local o = battle.spawn(ELEMBALL_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = element
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    end
                end
            elseif s.timer >= 20 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- Chip Definitions (15 chips)
-- =============================================================================
local minibomb: Chip = {
    action = make_bomb_throw_action("minibomb/action", MINI_VAR),
    codes = { "B", "E", "G", "L", "O", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 8,
    damage = 50,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local lilbomb: Chip = {
    action = make_bomb_throw_action("lilbomb/action", LIL_VAR),
    codes = { "F", "J", "O", "Q", "T", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 12,
    damage = 50,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local crosbomb: Chip = {
    action = make_bomb_throw_action("crosbomb/action", CROSS_VAR),
    codes = { "D", "J", "O", "Q", "T", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 16,
    damage = 60,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local bigbomb: Chip = {
    action = make_bomb_throw_action("bigbomb/action", BIG_VAR),
    codes = { "O", "Q", "T", "V", "Y", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 70,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local cannball: Chip = {
    action = make_ballistic_action("cannball/action", 0, 300),
    codes = { "O", "P", "Q", "R", "S", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 3,
    mb = 22,
    damage = 150,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local wrecker: Chip = {
    action = make_ballistic_action("wrecker/action", 1, 0),
    codes = { "O", "Q", "S", "U", "W", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 2,
    mb = 16,
    damage = 80,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local freezbom: Chip = {
    action = make_ballistic_action("freezbom/action", 2, 0),
    codes = { "A", "I", "J", "Q", "U", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 4,
    mb = 56,
    damage = 180,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local blkbomb: Chip = {
    action = make_spawn_throw_action("blkbomb/action", BLKBOMB_KIND, 1),
    codes = { "B", "G", "F", "P", "R", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 4,
    mb = 64,
    damage = 200,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local treebom1: Chip = {
    action = make_spawn_throw_action("treebom1/action", TREEBOM_KIND, 4),
    codes = { "B", "G", "H", "P", "R", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 0,
    mb = 10,
    damage = 100,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local treebom2: Chip = {
    action = make_spawn_throw_action("treebom2/action", TREEBOM_KIND, 4),
    codes = { "C", "D", "J", "N", "S", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 1,
    mb = 15,
    damage = 120,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local treebom3: Chip = {
    action = make_spawn_throw_action("treebom3/action", TREEBOM_KIND, 4),
    codes = { "K", "O", "P", "T", "V", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 2,
    mb = 20,
    damage = 150,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local prism: Chip = {
    action = make_spawn_throw_action("prism/action", PRISM_KIND, 0),
    codes = { "B", "C", "L", "N", "Q", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 2,
    mb = 24,
    damage = 0,
    hit_param = 0,
    lockout = 60,
    flags = { "standard_library", "library" },
}

local aquaball: Chip = {
    action = make_elemball_action("aquaball/action", 2),
    codes = { "A", "B", "Q", "T", "W", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 2,
    mb = 20,
    damage = 10,
    hit_param = 0,
    lockout = 30,
    flags = { "has_damage", "standard_library", "library" },
}

local elecball: Chip = {
    action = make_elemball_action("elecball/action", 3),
    codes = { "E", "H", "J", "K", "V", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 20,
    damage = 10,
    hit_param = 0,
    lockout = 30,
    flags = { "has_damage", "standard_library", "library" },
}

local heatball: Chip = {
    action = make_elemball_action("heatball/action", 1),
    codes = { "C", "F", "R", "S", "U", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 2,
    mb = 20,
    damage = 10,
    hit_param = 0,
    lockout = 30,
    flags = { "has_damage", "standard_library", "library" },
}

return {
    minibomb = minibomb,
    lilbomb = lilbomb,
    crosbomb = crosbomb,
    bigbomb = bigbomb,
    cannball = cannball,
    wrecker = wrecker,
    freezbom = freezbom,
    blkbomb = blkbomb,
    treebom1 = treebom1,
    treebom2 = treebom2,
    treebom3 = treebom3,
    prism = prism,
    aquaball = aquaball,
    elecball = elecball,
    heatball = heatball,
}
