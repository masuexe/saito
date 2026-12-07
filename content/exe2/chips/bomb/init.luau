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
local looks = require("@exelib/looks")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")

local BOMB_SPRITE = asset.sprite("bomb")
local IRON_BALL_SPRITE = asset.sprite("spreader-burst") -- AE2E `Atk05` (`0x080A62C0`): `"10-09"`
local FREEZBOM_SPRITE = asset.sprite("freezbom") -- AE2E `Atk8A` (`0x080B7DC0`): `"0c-36"`
local ELEMBALL_SPRITE = asset.sprite("elemball") -- AE2E `Atk1C` (`0x080A8A9C`): `"10-1a"`
local ELEMBALL_COUNTER_SPRITE = asset.sprite("elemball-counter") -- AE2E `Eff18` (`0x080BC190`): `"14-13"`
local BLKBOMB_SPRITE = asset.sprite("blkbomb")
local PRISM_THROWN_SPRITE = asset.sprite("prism-thrown")
local PRISM_THROWN_LOOK = attachment.look { sprite = PRISM_THROWN_SPRITE, palette = 0 }
local PRISM_SPRITE = asset.sprite("prism")
local OLDWOOD_TOWER_SPRITE = asset.sprite("oldwood-tower") -- AE2E `Atk25`: `"0c-0d"`
local TREEBOM_SEED_SPRITE = asset.sprite("treebom-seed") -- AE2E `Atk27`: `"10-27"`

local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 29 }
local PUFF_WRECKER_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 0, palette = 0, steps = 16 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local PRISM_SPARK_FX = new.effect { sprite = asset.sprite("prism-spark"), anim = 0, palette = 0, steps = 9 }
local TREEBOM_PILLAR_FX = new.effect { sprite = asset.sprite("treebom-pillar"), anim = 0, palette = 0, steps = 36 }
local FREEZBOM_FROST_FX = new.effect { sprite = asset.sprite("freezbom-pillar"), anim = 0, palette = 0, steps = 13 }
local FREEZBOM_PILLAR_FX = new.effect { sprite = asset.sprite("freezbom-pillar"), anim = 1, palette = 0, steps = 15 }
local AQUABALL_BURST_FX = new.effect { sprite = asset.sprite("bubbler-burst"), anim = 0, palette = 0, steps = 26 }
local ELECBALL_BURST_FX = new.effect { sprite = asset.sprite("thunderman-bolt"), anim = 0, palette = 0, steps = 8 }

local THROW_SOUND = asset.sound("minibomb-throw")
local BLAST_SOUND = asset.sound("hit-bomb")
local BIG_BLAST_SOUND = asset.sound("big-explosion")
local CRACK_SOUND = asset.sound("panel-crack")
local FROST_CHIME_SOUND = asset.sound("frost-chime")
local FREEZE_SOUND = asset.sound("freeze")
local HEAT_BURST_SOUND = asset.sound("heat-burst")
local LIGHTNING_SOUND = asset.sound("lightning")
local BUBBLE_WRAP_SOUND = asset.sound("bubble-wrap")
local HIT_SOUND = asset.sound("hit") -- AE2E `Atk1C` (`0x080A8A9C`): SFX `0x6F`
local PRISM_LAND_SOUND = asset.sound("prism-land")

local SOLID_PANEL = 0x10
local OCCUPIED_PANEL = 0x3F880080

-- =============================================================================
-- 1. Standard Thrown Bombs: MiniBomb (1x1), LilBomb (1x3), CrosBomb (+), BigBomb (3x3)
--    AE2E `Atk03` (`0x080A5E30`): `hit_mod = 0` (no mercy iframes!), released on tick 7.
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

local MINI_VAR = bomb_variant(regions.single, 0)
local LIL_VAR = bomb_variant(regions.wide, 0)
local CROSS_VAR = bomb_variant(regions.plus, 0)
local BIG_VAR = bomb_variant(regions.square, 0)

type ThrowActState = { timer: number, fizzle: boolean }

local function make_bomb_throw_action(id: string, variant: BombVariant): Action
    local thrower = bombs.thrower(variant)
    return new.action {
        id = id,
        state = { timer = "u16", fizzle = "bool" },
        update = function(me: Object, s: ThrowActState)
            if me.step_init == 0 then
                me:set_animation(anims.BOMB_THROW)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, bombs.held, "related", 0)
                s.timer = 0
                s.fizzle = false
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 7 then
                battle.play_sound(THROW_SOUND)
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
-- 2. Ballistic Heavy / Freeze Bombs: CannBall, Wrecker (`Atk05`), FreezBom (`Atk8A`)
-- =============================================================================
local BALL_SPEED_X = 0x02_C000
local FREEZBOM_SPEED_X = 0x02_E666
local BALL_INIT_VZ = 0x02_72EF
local BALL_GRAVITY = -0x2800
local BALL_FLIGHT_TICKS = 45
local FREEZBOM_FLIGHT_TICKS = 40

type BallisticState = {
    land_px: number,
    land_py: number,
    ticks_left: number,
    vz: number,
    mode: number, -- 0 = cannball, 1 = wrecker, 2 = freezbom
    frost_wait: number,
}

local FREEZE_240 = statuses.freeze

local BALLISTIC_KIND = new.kind {
    id = "bomb/cannball",
    pool = "attack",
    state = {
        land_px = "i8",
        land_py = "i8",
        ticks_left = "u8",
        vz = "i32",
        mode = "u8",
        frost_wait = "u8",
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
            sprite:load(if s.mode == 2 then FREEZBOM_SPRITE else IRON_BALL_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = 0
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks_left = if s.mode == 2 then FREEZBOM_FLIGHT_TICKS else BALL_FLIGHT_TICKS
            s.vz = BALL_INIT_VZ
            s.frost_wait = 0
            local vx = if s.mode == 2 then FREEZBOM_SPEED_X else BALL_SPEED_X
            me.vel = Vec3.new(me.facing * vx, 0, BALL_INIT_VZ)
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
            if s.frost_wait > 0 then
                s.frost_wait -= 1
                if s.frost_wait == 0 then
                    local lx, ly = s.land_px, s.land_py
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
                        hit_mod = 0, -- AE2E `Atk8A` (`0x080B7F18`): `hit_mod = 0`!
                        status = FREEZE_240,
                        active = 15,
                    })
                    battle.region_effects(lx, ly, regions.plus, me.alliance, FREEZBOM_PILLAR_FX, 0)
                    me:set_lifecycle("destroy")
                end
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
            local end_x = (40 * lx - 140) * 0x10000
            local end_y = (24 * ly - 20) * 0x10000
            me.pos = Vec3.new(end_x, end_y, 0)
            if s.mode == 2 then
                me.visible = false
                if field.valid(lx, ly) and field.solid(lx, ly) then
                    battle.region_effects(lx, ly, regions.plus, me.alliance, FREEZBOM_FROST_FX, 0)
                    battle.play_sound(FROST_CHIME_SOUND)
                    s.frost_wait = 11
                    return
                end
                battle.effect(Vec3.new(end_x, end_y, 0), PUFF_FX)
                me:set_lifecycle("destroy")
                return
            end

            -- AE2E `Atk05` (`0x080A6406`): BOTH Wrecker (`mode = 1`) and CannBall (`mode = 0`)
            -- call `0x080085D0` (breaks unoccupied solid panel; cracks occupied solid panel)
            -- and play SFX `0x7B` unconditionally!
            battle.play_sound(CRACK_SOUND)
            if field.valid(lx, ly) and field.solid(lx, ly) then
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
                if not field.break_empty(lx, ly) then
                    field.crack(lx, ly)
                end
            end
            battle.effect(Vec3.new(end_x, end_y, 0), if s.mode == 1 then PUFF_WRECKER_FX else PUFF_FX)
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
        state = { timer = "u16", fizzle = "bool" },
        update = function(me: Object, s: ThrowActState)
            if me.step_init == 0 then
                -- AE2E `ChipAct47_FreezBom` (`0x0808881E`): requires Aqua Style!
                if mode == 2 and api.style_element(me.alliance) ~= "aqua" then
                    api.start_fizzle(me)
                    s.timer = 0
                    s.fizzle = true
                    me.step_init = 4
                    return
                end
                me:set_animation(anims.BOMB_THROW)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                s.fizzle = false
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.fizzle then
                if s.timer >= 10 then
                    me:exit_attack()
                end
                return
            end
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
--    AE2E (`0x080B75EC`, `0x080B7870`, `0x080A9FD4`):
--    - `Prism`: `0c-38` thrown (`30`f arc + `6`f settle, SFX `0x7E`) -> `10-34` landed Class-1
--      obstacle (`600`f = 10.0s, blinks last `180`f, `HP = 0xFFFF` immune to HP depletion, broken
--      only by Break / actor overlap / broken panel / Class-1 eviction). Relays any `damage > 0`
--      taken from either alliance (`0`f cooldown, works during screen dim & real-time) as `Null`
--      (`element = 0`), `hit_mod = 0`, onto surrounding 8-ring panels occupied by enemy actors!
--    - `TreeBom1..3`: `0c-28` seed (`42`f flight, `90`f planted; Aqua hit doubles damage `2x` &
--      erupts immediately in 5-panel `+` Wood cross `0c-07`). Hitting `Prism` (`AE2E` `0x080A9FC0`)
--      triggers 1 single hit on `Prism` and vanishes immediately!
-- =============================================================================
type PrismState = {
    land_px: number,
    land_py: number,
    ticks_left: number,
    settle_ticks: number,
    vz: number,
    landed: boolean,
}

local PRISM_FLIGHT_TICKS = 30
local PRISM_SPEED_X = 0x04_2AAA
local PRISM_INIT_VZ = 0x01_B800
local PRISM_GRAVITY = -0x2800
local TREEBOM_FLIGHT_TICKS = 40
local TREEBOM_SPEED_X = 0x02_E666
local BLKBOMB_FLIGHT_TICKS = 40

local function actor_on_panel(px: number, py: number, side_filter: number?): boolean
    for s = 0, 1 do
        if side_filter == nil or side_filter == s then
            for _, a in battle.alive_actors(s) do
                if a.panel_x == px and a.panel_y == py and not a:status("dead") then
                    return true
                end
            end
        end
    end
    return false
end

local PRISM_KIND: Kind
PRISM_KIND = new.kind {
    id = "bomb/prism",
    pool = "attack",
    state = {
        land_px = "i8",
        land_py = "i8",
        ticks_left = "u8",
        settle_ticks = "u8",
        vz = "i32",
        landed = "bool",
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
            sprite:load(PRISM_THROWN_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks_left = PRISM_FLIGHT_TICKS
            s.settle_ticks = 6
            s.vz = PRISM_INIT_VZ
            s.landed = false
            me.vel = Vec3.new(me.facing * PRISM_SPEED_X, 0, PRISM_INIT_VZ)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                if me.has_collision then
                    me.collision:remove()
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
                if s.ticks_left > 0 then
                    s.ticks_left -= 1
                    if s.ticks_left > 0 then
                        local vz = int.i32(s.vz + PRISM_GRAVITY)
                        s.vz = vz
                        local p = me.pos
                        local nz = math.max(0, int.i32(p.z + vz))
                        me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, nz)
                        me:update_sprite()
                        return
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
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                    battle.play_sound(PRISM_LAND_SOUND)
                end
                if s.settle_ticks > 0 then
                    s.settle_ticks -= 1
                    me:update_sprite()
                    if s.settle_ticks > 0 then
                        return
                    end
                end
                local lx, ly = s.land_px, s.land_py
                if not field.valid(lx, ly) or not field.check(lx, ly, SOLID_PANEL, OCCUPIED_PANEL) then
                    battle.effect(me.pos, PUFF_FX)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x, me.panel_y = lx, ly
                me.future_panel_x, me.future_panel_y = lx, ly
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me.sprite:load(PRISM_SPRITE)
                me.sprite.shadow = "with_sprite"
                me.sprite.palette = 0
                me.anim, me.anim_loaded = 0, 0xFF
                me.hp, me.max_hp = 32000, 32000
                me.timer = 600
                me.run_while_dimmed = true
                if not me:create_collision() then
                    me:free()
                    return
                end
                me:setup_collision(collision.neutral_object, collision.everything, 3)
                me.collision.self_damage = 0
                me.collision:set_region(regions.single)
                me.collision:present()
                obstacle.register(me, me.alliance, 1)
                s.landed = true
                me:update_sprite()
                return
            end

            -- Landed Prism (`Atk 0x86`): evicted (`me.hp == 0`), panel broken, or overlapped by actor -> shatter!
            local c = me.collision
            c:remove()
            if me.hp == 0 or not field.solid(me.panel_x, me.panel_y) or actor_on_panel(me.panel_x, me.panel_y, nil) then
                c:set_region(nil)
                obstacle.unregister(me)
                battle.effect(me.pos, PUFF_FX)
                battle.play_sound(BLAST_SOUND)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end

            me.sprite.white = false
            local raw_flags = c.hit_flags
            local raw_elems = c.damage_elements
            local prev_hp = me.hp
            if me:take_damage(0) < 0 then
                me.hp = 0
            end
            me:hit_spark()
            local took = prev_hp - me.hp

            -- Break hit (`0x00000002` or Break element bit `0x10`) shatters Prism!
            if bit32.btest(raw_flags, 0x00000002) or bit32.btest(raw_elems, 0x10) then
                c:set_region(nil)
                obstacle.unregister(me)
                battle.effect(me.pos, PUFF_FX)
                battle.play_sound(BLAST_SOUND)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end

            -- Reset HP (`0xFFFF` behavior in AE2E `0x080B76A8`) so non-Break damage never depletes Prism!
            me.hp = 32000

            if took > 0 then
                local relay_dmg = math.min(9999, took)
                local opp_side = bit32.bxor(me.alliance, 1)
                local dimmed_now = battle.dimmed()
                local spawned_any = false
                for dy = -1, 1 do
                    for dx = -1, 1 do
                        if dx ~= 0 or dy ~= 0 then
                            local tx, ty = me.panel_x + dx, me.panel_y + dy
                            if field.valid(tx, ty) and actor_on_panel(tx, ty, opp_side) then
                                spawned_any = true
                                local spec: HitboxSpec = {
                                    panel_x = tx,
                                    panel_y = ty,
                                    element = 0, -- Always Null (`AE2E` `0x080B7760`)!
                                    z = 0,
                                    region = regions.single,
                                    hit_effect = sparks.elec,
                                    target = collision.hits_navis,
                                    self_type = if dimmed_now then collision.piercing else collision.attack,
                                    damage = relay_dmg,
                                    stamina = 0,
                                    hit_mod = 0, -- NO Mercy iframes (`AE2E` `hit_mod = 0`)!
                                }
                                if dimmed_now then
                                    hitbox.dim(me, spec)
                                else
                                    hitbox.spawn(me, spec)
                                end
                                local cx, cy = field.center(tx, ty)
                                local fx = battle.effect(Vec3.new(cx, cy, 0x0C_0000), PRISM_SPARK_FX)
                                if fx and dimmed_now then
                                    fx.run_while_dimmed = true
                                end
                            end
                        end
                    end
                end
                local _ = spawned_any
            end

            if not battle.dimmed() then
                me.timer -= 1
                if me.timer <= 0 then
                    c:set_region(nil)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.visible = if me.timer <= 180 then (me.timer % 2 == 0) else true
                me:update_sprite()
            else
                me.visible = true
                me:update_sprite_while_dimmed()
            end
            c:present()
        else
            me:destroy()
        end
    end,
}

type TreeBomTowerState = {
    active_ticks: number,
    step_ticks: number,
    stage: number,
    hit_done: boolean,
}

local TREEBOM_TOWER_KIND: Kind
TREEBOM_TOWER_KIND = new.kind {
    id = "bomb/treebom-tower",
    pool = "attack",
    state = {
        active_ticks = "u8",
        step_ticks = "u8",
        stage = "u8",
        hit_done = "bool",
    },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: TreeBomTowerState
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(OLDWOOD_TOWER_SPRITE)
            sp.shadow = "with_sprite"
            sp.palette = 0
            sp:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 1)
            me.collision:set_hit_effect(sparks.wood)
            me.collision:set_region(nil)
            battle.play_sound(FROST_CHIME_SOUND)
            s.stage = 0
            s.hit_done = false
            me.timer = 11
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if not s.hit_done and c.hit_flags ~= 0 then
                me:hit_spark()
                s.hit_done = true
                c:set_region(nil)
            end
            if battle.dimmed() then
                if s.stage == 1 and not s.hit_done then
                    c:present()
                end
                return
            end
            if s.stage == 0 then
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 1
                    me.anim, me.anim_loaded = 1, 0xFF
                    local ticks = if s.active_ticks > 0 then s.active_ticks else 16
                    s.step_ticks = ticks
                    me.timer = ticks
                    if not s.hit_done then
                        c:set_region(regions.single)
                    end
                end
            elseif s.stage == 1 then
                if not s.hit_done then
                    field.highlight(me.panel_x, me.panel_y)
                end
                if s.step_ticks > 0 then
                    s.step_ticks -= 1
                    if s.step_ticks == 0 then
                        local nx = me.panel_x + me.facing
                        if field.valid(nx, me.panel_y) and field.solid(nx, me.panel_y) then
                            local nxt = battle.spawn(TREEBOM_TOWER_KIND)
                            if nxt then
                                nxt.panel_x, nxt.panel_y = nx, me.panel_y
                                nxt.alliance, nxt.flip = me.alliance, me.flip
                                nxt.element = 4
                                nxt:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                                ;(nxt.state :: TreeBomTowerState).active_ticks = s.active_ticks
                            end
                        end
                    end
                end
                me.timer -= 1
                if me.timer <= 0 then
                    c:set_region(nil)
                    s.stage = 2
                    me.anim, me.anim_loaded = 2, 0xFF
                    me.timer = 10
                end
            else
                me.timer -= 1
                if me.timer <= 0 then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            if s.stage == 1 and not s.hit_done then
                c:present()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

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
            sprite:load(TREEBOM_SEED_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks_left = TREEBOM_FLIGHT_TICKS
            s.vz = BALL_INIT_VZ
            s.planted = false
            s.fuse = 90
            me.vel = Vec3.new(me.facing * TREEBOM_SPEED_X, 0, BALL_INIT_VZ)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                if me.has_collision then
                    me.collision:remove()
                    me.collision:set_region(nil)
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                if me.has_collision then
                    me.collision:present()
                end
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
                me.hp, me.max_hp = 32000, 32000
                if me:create_collision() then
                    me:setup_collision(collision.elemball_self, collision.elemball_target, 1)
                    me.collision.self_damage = me.damage
                    me.collision:set_hit_effect(sparks.wood)
                    me.collision:set_region(regions.single)
                    me.collision:present()
                end
                s.planted = true
                s.fuse = 90
                me:update_sprite()
                return
            end

            local c = if me.has_collision then me.collision else nil
            if c then
                c:remove()
            end
            if not field.solid(me.panel_x, me.panel_y) then
                if c then
                    c:set_region(nil)
                end
                battle.effect(me.pos, PUFF_FX)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local raw_flags = if c then c.hit_flags else 0
            local aqua_dmg = if c then c:element_damage(2) else 0
            if aqua_dmg > 0 then
                if c then
                    c:set_region(nil)
                end
                local erupt_dmg = math.min(9999, me.damage * 2)
                local nx = me.panel_x + me.facing
                if field.valid(nx, me.panel_y) and field.solid(nx, me.panel_y) then
                    local tw = battle.spawn(TREEBOM_TOWER_KIND)
                    if tw then
                        tw.panel_x, tw.panel_y = nx, me.panel_y
                        tw.alliance, tw.flip = me.alliance, me.flip
                        tw.element = 4
                        tw:set_damage_word(int.u32(erupt_dmg + me.stamina * 0x10000))
                        ;(tw.state :: TreeBomTowerState).active_ticks = 4
                    end
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if bit32.btest(raw_flags, 0x3F800002) then
                if c then
                    c:set_region(nil)
                end
                me:hit_spark()
                battle.effect(me.pos, PUFF_FX)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            s.fuse -= 1
            if s.fuse <= 0 then
                if c then
                    c:set_region(nil)
                end
                local nx = me.panel_x + me.facing
                if field.valid(nx, me.panel_y) and field.solid(nx, me.panel_y) then
                    local tw = battle.spawn(TREEBOM_TOWER_KIND)
                    if tw then
                        tw.panel_x, tw.panel_y = nx, me.panel_y
                        tw.alliance, tw.flip = me.alliance, me.flip
                        tw.element = 4
                        tw:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                        ;(tw.state :: TreeBomTowerState).active_ticks = 16
                    end
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if c then
                c:present()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_spawn_throw_action(id: string, kind: Kind, element: number, register_class_on_throw: number?): Action
    return new.action {
        id = id,
        state = { timer = "u16", fizzle = "bool" },
        update = function(me: Object, s: ThrowActState)
            if me.step_init == 0 then
                me:set_animation(anims.BOMB_THROW)
                me:open_counter_window()
                me:set_status("using_action", true)
                if kind == PRISM_KIND then
                    attachment.attach(me, PRISM_THROWN_LOOK, "related", 0)
                end
                s.timer = 0
                s.fizzle = false
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 7 then
                me.related1 = nil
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
                    if register_class_on_throw ~= nil then
                        o.hp, o.max_hp = 40, 40
                        obstacle.register(o, me.alliance, register_class_on_throw)
                    end
                end
            elseif s.timer >= 22 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 4. BlkBomb (`blkbomb`, Chip 255): Class-1 40-HP Fire-detonated bomb (`0` land dmg, `0xED` area blast)!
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
                obstacle.unregister(me)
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
            me.hp, me.max_hp = 40, 40
            s.blast_dmg = me.damage
            s.ticks_left = BLKBOMB_FLIGHT_TICKS
            s.vz = BALL_INIT_VZ
            s.landed = false
            me.vel = Vec3.new(me.facing * BALL_SPEED_X, 0, BALL_INIT_VZ)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() or me.hp == 0 then
                if me.has_collision then
                    me.collision:remove()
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
                -- AE2E `Atk8B_BlkBomb` (`0x080B8156`): checks ONLY `IsObjPanelSolid` (no occupancy check);
                -- overlapping an enemy deals `200` Null Break (`hit_mod = 0`) and destroys cleanly with `SFX 0x76`!
                if not field.valid(lx, ly) or not field.solid(lx, ly) then
                    local end_x = (40 * lx - 140) * 0x10000
                    local end_y = (24 * ly - 20) * 0x10000
                    battle.effect(Vec3.new(end_x, end_y, 0), PUFF_FX)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x, me.panel_y = lx, ly
                me.future_panel_x, me.future_panel_y = lx, ly
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me.hp, me.max_hp = 40, 40
                me.timer = 6000
                me.run_while_dimmed = true
                battle.play_sound(PRISM_LAND_SOUND)
                battle.shake_camera(1, 15)
                if not me:create_collision() then
                    obstacle.unregister(me)
                    me:free()
                    return
                end
                me:setup_collision(collision.neutral_object, collision.everything, 0)
                me.collision.self_damage = s.blast_dmg
                me.collision:set_hit_effect(sparks.breaking)
                me.collision:set_region(regions.single)
                me.collision:present()
                s.landed = true
                me:update_sprite()
                return
            end

            local c = me.collision
            c:remove()
            local raw_flags = c.hit_flags
            local fire_dmg = c:element_damage(1)
            local pnl = field.panel(me.panel_x, me.panel_y)
            if pnl and pnl.kind == "lava" then
                field.overwrite(me.panel_x, me.panel_y, "normal")
                fire_dmg += 1
            end
            if me:take_damage(0) < 0 then
                me.hp = 0
            end
            if bit32.btest(raw_flags, 0x3F800002) then
                me.hp = 0
            end
            me:hit_spark()
            if fire_dmg > 0 then
                -- Ignited by Fire: blasts all panels of whichever side's area BlkBomb sits on!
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
                battle.play_sound(BIG_BLAST_SOUND)
                battle.shake_camera(1, 60)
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
                battle.play_sound(BLAST_SOUND)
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
-- 5. AquaBall / ElecBall / HeatBall (Chips 100..102, AE2E `ChipAct25` `0x0808788E`,
--    `Atk1C` `0x080A8A9C`, and `Eff18` `0x080BC190`):
--    Class-1 slow-drifting orb (`vx = 0x00_9999` = `0.6 px/f`, `"10-1a"` pal `0/1/2`, SFX `0xAB`):
--    - Displays floating 3-digit counter `1..999` via `"14-13"` (`Eff18`, `z + 48 px`, `SpriteNoMirrorFlip`).
--    - Vertical sine bobbing (`phase += 2`, `±6 px` around `z = 24 px`, `0x080A8C16`).
--    - Checks contact (`0x3F800000` Navi/obstacle — NEVER projectiles) BEFORE absorbing damage (`0x080A8D5A`):
--      touching any enemy Navi, enemy obstacle, or neutral obstacle immediately blasts ALL 9 PANELS
--      of the side owning `(panel_x, panel_y)` (`hit_mod = 3`) using the current accumulated counter.
--    - Opposing push (`0x0800`/`0x0400`, `0x080A8E18`) reverses direction & target alliance.
--    - Popped harmlessly if hit by its elemental weakness (`Elec` vs Aqua, `Wood` vs Elec, `Aqua` vs Heat).
--    - Absorbs any other incoming attack's damage up to `999` (`0x03E7`), playing SFX `0x6F`.
-- =============================================================================
type ElemBallState = {
    counter: number,
    init_ticks: number,
    bob_phase: number,
}

-- Matches `navi` (`0x0C`), `own_body` (`0x03`), `own_object` (`0x30`), `neutral_object` (`0x00800000`), and `breaking` (`0x02`),
-- excluding non-Break attacks (`0x80000000` / `0x40000000`) — exact AE2E `0x3E000040` semantics.
local ELEMBALL_CONTACT_MASK = 0x3F800002

-- Exact AE2E `0x08004A6C` integer sine table (256 = 1.0, quarter-wave indices 0..64):
local SIN_Q256: { number } = {
    0, 6, 12, 18, 25, 31, 37, 43, 49, 56, 62, 68, 74, 80, 86, 92,
    97, 103, 109, 115, 120, 126, 131, 136, 142, 147, 152, 157, 162, 167, 171, 176,
    181, 185, 189, 193, 197, 201, 205, 209, 212, 216, 219, 222, 225, 228, 231, 234,
    236, 238, 241, 243, 244, 246, 248, 249, 251, 252, 253, 254, 254, 255, 255, 255,
    256,
}

local function sin256(phase: number): number
    local p = phase % 256
    if p <= 64 then
        return SIN_Q256[p + 1]
    elseif p <= 128 then
        return SIN_Q256[129 - p]
    elseif p <= 192 then
        return -SIN_Q256[p - 127]
    else
        return -SIN_Q256[257 - p]
    end
end

-- Exact AE2E `Eff18` (`0x080BC1E4..0x080BC274`) 3-digit bitmask table for `"14-13"` (`hidden_parts`):
local ELEMBALL_DIGIT_BITS: { [number]: number } = {
    [0] = 0x00400000,
    [1] = 0x80000000,
    [2] = 0x40000000,
    [3] = 0x20000000,
    [4] = 0x10000000,
    [5] = 0x08000000,
    [6] = 0x04000000,
    [7] = 0x02000000,
    [8] = 0x01000000,
    [9] = 0x00800000,
}

local function elemball_counter_hidden_parts(value: number): number
    local n = math.clamp(math.floor(value), 0, 999)
    local mask = 0xFFFFFFFC
    local hundreds = math.floor(n / 100)
    local rem = n % 100
    local tens = math.floor(rem / 10)
    local ones = rem % 10
    if hundreds ~= 0 then
        mask = bit32.band(mask, bit32.bnot(ELEMBALL_DIGIT_BITS[hundreds]))
    end
    if tens ~= 0 or hundreds ~= 0 then
        mask = bit32.band(mask, bit32.bnot(bit32.rshift(ELEMBALL_DIGIT_BITS[tens], 10)))
    end
    mask = bit32.band(mask, bit32.bnot(bit32.rshift(ELEMBALL_DIGIT_BITS[ones], 20)))
    return mask
end

local ELEMBALL_COUNTER_KIND = new.kind {
    id = "bomb/elemball-counter",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local orb = me.related1
            if battle.over() or not orb or not orb.active or not orb.visible then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(ELEMBALL_COUNTER_SPRITE)
            sp.shadow = "with_sprite"
            -- AE2E `Eff18` (`0x080BC1D6` `SpriteNoMirrorFlip`): keep digits unmirrored on Console 1!
            looks.by_console(sp, "hflip", false, true)
            me.anim, me.anim_loaded = 0, 0xFF
            local es = orb.state :: ElemBallState
            sp.hidden_parts = elemball_counter_hidden_parts(es.counter)
            local op = orb.pos
            me.pos = Vec3.new(op.x, op.y, int.i32(op.z + 0x30_0000))
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local orb = me.related1
            if battle.over() or not orb or not orb.active or not orb.visible then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local es = orb.state :: ElemBallState
            me.sprite.hidden_parts = elemball_counter_hidden_parts(es.counter)
            local op = orb.pos
            me.pos = Vec3.new(op.x, op.y, int.i32(op.z + 0x30_0000))
            if not battle.dimmed() then
                me:update_sprite()
            end
        else
            me:destroy()
        end
    end,
}

local function teardown_elemball(me: Object, c: Collision?)
    if c then
        c:set_region(nil)
    end
    local counter_fx = me.related1
    if counter_fx and counter_fx.active then
        counter_fx.visible = false
        counter_fx:set_lifecycle("destroy")
    end
    me.related1 = nil
    obstacle.unregister(me)
    me.visible = false
    me:set_lifecycle("destroy")
end

local ELEMBALL_KIND = new.kind {
    id = "bomb/elemball",
    pool = "attack",
    state = {
        counter = "u16",
        init_ticks = "u8",
        bob_phase = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: ElemBallState
            me.visible = true
            local sprite = me.sprite
            sprite:load(ELEMBALL_SPRITE)
            sprite.shadow = "ground"
            -- Aqua=0, Elec=1, Heat=2 (`0x080A8AE8`)
            sprite.palette = if me.element == 2 then 0 elseif me.element == 3 then 1 else 2
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            me.hp, me.max_hp = 32000, 32000
            s.counter = math.clamp(me.damage, 1, 999)
            s.init_ticks = 63
            s.bob_phase = 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            -- AE2E `0x080A8B30`: non-crushing `self_idx = 0x24`, `self_damage = 0` so floating orb does not crush obstacles!
            me:setup_collision(collision.elemball_self, collision.elemball_target, 0)
            me.collision.self_damage = 0
            me.collision:set_region(regions.single)
            -- Do NOT call `present()` in `init` (matching ROM `0x080A8B56`), so any Class-1 obstacle
            -- evicted on spawn finishes teardown before ElemBall begins colliding.
            local counter_fx = battle.spawn(ELEMBALL_COUNTER_KIND)
            if counter_fx then
                counter_fx.related1 = me
                counter_fx.alliance = me.alliance
                me.related1 = counter_fx
            end
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() or me.hp == 0 then
                teardown_elemball(me, c)
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            me.sprite.white = false
            local s = me.state :: ElemBallState

            -- Contact check FIRST (`0x080A8D5A..0x080A8D62`, `0x080A8B88..0x080A8B9C`):
            -- touching any enemy actor, enemy obstacle, or neutral obstacle skips absorption
            -- and blasts all 9 panels of the turf owning `(panel_x, panel_y)`!
            local hf = c.hit_flags
            if bit32.band(hf, ELEMBALL_CONTACT_MASK) ~= 0 then
                local pnl = field.panel(me.panel_x, me.panel_y)
                local turf_side = if pnl then pnl.alliance else bit32.bxor(me.alliance, 1)
                local area = regions.area[turf_side]
                hitbox.spawn(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = me.element,
                    z = 0,
                    region = area,
                    hit_effect = sparks.of_element(me.element),
                    target = collision.hits_both_sides,
                    self_type = collision.both_sides_attack,
                    damage = s.counter,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                local burst_fx = if me.element == 2
                    then AQUABALL_BURST_FX
                    elseif me.element == 3 then ELECBALL_BURST_FX
                    else TREEBOM_PILLAR_FX
                local burst_sfx = if me.element == 2
                    then FREEZE_SOUND
                    elseif me.element == 3 then LIGHTNING_SOUND
                    else HEAT_BURST_SOUND
                battle.region_effects(me.panel_x, me.panel_y, area, turf_side, burst_fx, 0)
                battle.play_sound(burst_sfx)
                teardown_elemball(me, c)
                return
            end

            -- Push / Wind direction reversal (`0x080A8E18`): opposing pushing bit flips alliance & velocity.
            local opp_push_bit = if me.alliance == 0 then 0x00000800 else 0x00000400
            if bit32.band(hf, opp_push_bit) ~= 0 then
                me.alliance = bit32.bxor(me.alliance, 1)
                me.flip = me.alliance
                me:reset_collision_types(collision.elemball_self, collision.elemball_target, 0)
                me.collision.self_damage = 0
            end

            -- Weakness check (`0x080A8D6E`): Elec (3) pops AquaBall (2), Wood (4) pops ElecBall (3), Aqua (2) pops HeatBall (1)!
            local weak_elem = if me.element == 2 then 3 elseif me.element == 3 then 4 else 2
            local weak_dmg = c:element_damage(weak_elem)
            local prev_hp = me.hp
            local remain = me:take_damage(0)
            local absorbed = if remain < 0 then prev_hp else (prev_hp - me.hp)
            me.hp = 32000
            if weak_dmg > 0 then
                battle.effect(me.pos, PUFF_FX)
                teardown_elemball(me, c)
                return
            end
            if absorbed > 0 then
                s.counter = math.min(999, s.counter + absorbed)
                me.sprite.white = true
                battle.play_sound(HIT_SOUND)
            end

            if s.init_ticks > 0 then
                s.init_ticks -= 1
                if s.init_ticks == 0 then
                    me.anim, me.anim_loaded = 1, 0xFF
                    battle.play_sound(BUBBLE_WRAP_SOUND)
                end
            else
                s.bob_phase = (s.bob_phase + 2) % 256
                local p = me.pos
                local bob_z = int.i32(0x18_0000 + sin256(s.bob_phase) * 6 * 256)
                me.pos = Vec3.new(int.i32(p.x + me.facing * 0x00_9999), p.y, bob_z)
                me:set_panel_from_coordinates()
                if not field.valid(me.panel_x, me.panel_y) then
                    teardown_elemball(me, c)
                    return
                end
                c.panel_x, c.panel_y = me.panel_x, me.panel_y
            end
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
        state = { timer = "u16", fizzle = "bool" },
        update = function(me: Object, s: ThrowActState)
            if me.step_init == 0 then
                me:set_animation(anims.FLAMETHROWER)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                s.fizzle = false
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 1 then
                local tx = me.panel_x + me.facing
                if field.valid(tx, me.panel_y) then
                    local o = battle.spawn(ELEMBALL_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = element
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        obstacle.register(o, me.alliance, 1)
                    end
                end
            elseif s.timer == 15 then
                me:set_animation(anims.FLAMETHROWER_HOLD)
            elseif s.timer >= 65 then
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
    action = make_spawn_throw_action("blkbomb/action", BLKBOMB_KIND, 0, 1),
    codes = { "B", "G", "F", "P", "R", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 4,
    mb = 64,
    damage = 200,
    hit_param = 0,
    lockout = 40,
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
    lockout = 0,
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
    lockout = 0,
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
    lockout = 0,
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
