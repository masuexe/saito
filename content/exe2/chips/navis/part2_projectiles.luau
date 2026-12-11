--!strict

local h = require("./helpers")
local statuses = require("../../rules/status")

local SPR, FX, SFX = h.SPR, h.FX, h.SFX
local collision, regions, sparks = h.collision, h.regions, h.sparks

-- =============================================================================
-- 0. HeatMan Flame Pillar (`Atk 0x53` `0x080AFA08`, `"10-18"`):
--    `SpriteHasShadow` (`ground`), `flip = alliance ^ 1`, `anim 0` (3f rise) -> `anim 1` (50f burn) -> `anim 2` (3f shrink).
-- =============================================================================
type HeatPillarState = { phase: number, tick: number, hit_done: boolean }

local HEATMAN_PILLAR_KIND = new.kind {
    id = "navis/heatman-pillar",
    pool = "attack",
    state = { phase = "u8", tick = "u8", hit_done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.heatman_pillar)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.run_while_dimmed = true
            local s = me.state :: HeatPillarState
            s.phase = 0
            s.tick = 3
            s.hit_done = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.fire)
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            local s = me.state :: HeatPillarState
            if not s.hit_done and c.hit_flags ~= 0 then
                me:hit_spark()
                s.hit_done = true
                c:set_region(nil)
            end
            s.tick -= 1
            if s.tick == 0 then
                if s.phase == 0 then
                    s.phase = 1
                    s.tick = 50
                    me.anim, me.anim_loaded = 1, 0xFF
                elseif s.phase == 1 then
                    s.phase = 2
                    s.tick = 3
                    me.anim, me.anim_loaded = 2, 0xFF
                else
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            if not s.hit_done then
                c:present()
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

-- =============================================================================
-- 1. ToadMan Homing Melody Note (`Atk 0x41` `0x080AD940`):
--    `"10-2a"` note advancing `1` col / `8`f over holes, steering `y` by `+-1` toward locked enemy,
--    dealing `100/140/180` Elec (`hit_mod = 1`) + `90`f `Paralyze` (`statuses.paralyze`, Mask `0x30` bit `0x01`)!
-- =============================================================================
local function dec_owner_snakes(me: Object)
    local owner = me.related1
    if owner and owner.active then
        local os = owner.state :: { active_snakes: number }
        if os.active_snakes > 0 then
            os.active_snakes -= 1
        end
    end
end

type ToadNoteState = { tick: number, has_lock: boolean, lock_side: number, lock_slot: number }

local TOAD_NOTE_KIND = new.kind {
    id = "navis/toad-note",
    pool = "attack",
    state = { tick = "u8", has_lock = "bool", lock_side = "u8", lock_slot = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.toadman_note)
            sp.shadow = "with_sprite"
            sp:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.run_while_dimmed = true
            ;(me.state :: ToadNoteState).tick = 8
            if not me:create_collision() then
                me:free()
                return
            end
            -- AE2E `0x080830BA`: Paralyze zeroes `col[+0x0B]` (`recv_hit_mod = 0`), so no flinch/mercy persists across dim!
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision.status_base = statuses.paralyze
            me.collision:set_hit_effect(sparks.elec)
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            battle.play_sound(SFX.toad_melody)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if c.hit_flags ~= 0 then
                dec_owner_snakes(me)
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: ToadNoteState
            s.tick -= 1
            if s.tick == 0 then
                s.tick = 8
                local nx = me.panel_x + me.facing
                local ny = me.panel_y
                if s.has_lock then
                    local enemies = battle.alive_actors(s.lock_side)
                    local tgt = enemies[s.lock_slot] or enemies[1]
                    if tgt then
                        local ahead = (tgt.panel_x - me.panel_x) * me.facing > 0
                        if ahead then
                            if tgt.panel_y > ny then
                                ny += 1
                            elseif tgt.panel_y < ny then
                                ny -= 1
                            end
                        end
                    end
                end
                if not field.valid(nx, ny) then
                    dec_owner_snakes(me)
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x, me.panel_y = nx, ny
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                c.panel_x, c.panel_y = nx, ny
                c:set_region(regions.single)
                field.highlight(nx, ny)
            end
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

-- =============================================================================
-- 2. SnakeMan Hole Snake (`Atk 0x48` `0x080AE6C4`):
--    `"10-23"` Wood snake emerging from an own-area hole (`z += 2` for `10`f, `0xB0`, `16` px/f 2D homing).
-- =============================================================================
type HoleSnakeState = { phase: number, tx: number, ty: number, vx: number, vy: number }

-- Deterministic integer sqrt (`floor(sqrt(n))`) for exact Euclidean velocity without `math.sqrt`/`math.atan2`.
local function isqrt(n: number): number
    if n <= 0 then
        return 0
    end
    local x = 65536
    if x * x < n then
        x = n
    end
    local y = math.floor((x + math.floor(n / x)) / 2)
    while y < x do
        x = y
        y = math.floor((x + math.floor(n / x)) / 2)
    end
    return x
end

local SNAKE_HOLE_KIND = new.kind {
    id = "navis/snakeman-hole-snake",
    pool = "attack",
    state = { phase = "u8", tx = "u8", ty = "u8", vx = "i32", vy = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.snakeman_snake)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.timer = 5
            me.run_while_dimmed = true
            ;(me.state :: HoleSnakeState).phase = 0
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local s = me.state :: HoleSnakeState
            if s.phase == 0 then
                me.pos = Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + 0x02_0000))
                me.timer -= 1
                if me.timer <= 0 then
                    s.phase = 1
                    me.timer = 48
                end
            elseif s.phase == 1 then
                me.timer -= 1
                if me.timer <= 0 then
                    s.phase = 2
                    me.anim, me.anim_loaded = 1, 0xFF
                    battle.play_sound(SFX.zapring)
                    me.timer = 9
                end
            elseif s.phase == 2 then
                me.timer -= 1
                if me.timer <= 0 then
                    s.phase = 3
                    local opp_side = bit32.bxor(me.alliance, 1)
                    local best: Object? = nil
                    local best_dy, best_dx, best_y = 99, 99, 99
                    for _, opp in battle.alive_actors(opp_side) do
                        local ahead_dx = (opp.panel_x - me.panel_x) * me.facing
                        if ahead_dx > 0 then
                            local dy = math.abs(opp.panel_y - me.panel_y)
                            local dx = ahead_dx
                            local ey = opp.panel_y
                            if
                                not best
                                or dy < best_dy
                                or (dy == best_dy and dx < best_dx)
                                or (dy == best_dy and dx == best_dx and ey < best_y)
                            then
                                best = opp
                                best_dy, best_dx, best_y = dy, dx, ey
                            end
                        end
                    end
                    if best then
                        s.tx, s.ty = best.panel_x, best.panel_y
                        local ex, ey = field.center(s.tx, s.ty)
                        local dx_px = (ex - me.pos.x) / 0x10000
                        local dy_px = (ey - me.pos.y) / 0x10000
                        local dist_q8 = math.max(1, isqrt((dx_px * dx_px + dy_px * dy_px) * 65536))
                        -- Exact Euclidean `16 px/f` (`0x10_0000` fixed-point speed)
                        s.vx = int.i32(math.round((dx_px * 0x10_0000 * 256) / dist_q8))
                        s.vy = int.i32(math.round((dy_px * 0x10_0000 * 256) / dist_q8))
                        me.timer = math.max(1, math.ceil(dist_q8 / (16 * 256)))
                    else
                        s.tx = 0
                        s.vx = me.facing * 0x10_0000
                        s.vy = 0
                        me.timer = 16
                    end
                end
            else
                me.pos = Vec3.new(int.i32(me.pos.x + s.vx), int.i32(me.pos.y + s.vy), 0x0A_0000)
                me.timer -= 1
                if me.timer <= 0 then
                    if s.tx ~= 0 and field.valid(s.tx, s.ty) then
                        h.dim_hitbox(me, {
                            panel_x = s.tx,
                            panel_y = s.ty,
                            element = 4, -- Wood
                            z = 0x0A_0000,
                            region = regions.single,
                            hit_effect = sparks.wood,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 1,
                        })
                        local ex, ey = field.center(s.tx, s.ty)
                        h.dim_effect(Vec3.new(ex, ey, 0), FX.splash, me.alliance)
                    end
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            me:update_sprite_while_dimmed()
        else
            dec_owner_snakes(me)
            me:destroy()
        end
    end,
}

-- =============================================================================
-- 3. GateMan Soldier (`Atk 0x82` `0x080B6B14`) & GateSP Cannonball (`Atk 0x0E` `0x080A7020`):
--    - Soldier: `"10-55"`, `flip = alliance ^ 1` (`0x080B6B60`):
--      Phase 0 (`0x080B6C78`, 32f): `shadow = "with_sprite"`, `anim 0` (jump out of chest), `SFX 0x81` at tick 16.
--      Phase 1 (`0x080B6CD0`): `shadow = "ground"`, `anim 1` (march loop), `4` px/f straight march, puffs on holes or 1st hit.
--    - GateSP: `"10-57"` `anim 1`, `flip = alliance ^ 1` (`0x080B7340`), `6`f/panel over holes, `0x74`/panel, stops on 1st hit.
-- =============================================================================
type GateSoldierState = { phase: number, tick: number }

local GATEMAN_SOLDIER_KIND = new.kind {
    id = "navis/gateman-soldier",
    pool = "attack",
    state = { phase = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            if not field.solid(me.panel_x, me.panel_y) then
                local cx, cy = field.center(me.panel_x, me.panel_y)
                h.dim_effect(Vec3.new(cx, cy, 0), FX.small_puff, me.alliance)
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.gateman_soldier)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            -- In AE2E, Pool 3 (`Atk82`) renders in front of Pool 1 (`Act4C_GateMan`); since `PACK2_CTRL`
            -- is in Pool 4, offset `(y + 1px, z + 1px)` to sort in front of GateMan at identical screen Y.
            me.pos = Vec3.new(me.pos.x, int.i32(me.pos.y + 0x1_0000), 0x1_0000)
            me.run_while_dimmed = true
            local s = me.state :: GateSoldierState
            s.phase = 0
            s.tick = 0
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.blast)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if c.hit_flags ~= 0 then
                battle.play_sound(SFX.deleted)
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GateSoldierState
            if s.phase == 0 then
                s.tick += 1
                if s.tick == 16 then
                    battle.play_sound(SFX.soldier_spawn)
                end
                if s.tick >= 32 then
                    s.phase = 1
                    me.anim, me.anim_loaded = 1, 0xFF
                    me.sprite.shadow = "ground"
                end
            else
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, p.z)
                me:set_panel_from_coordinates()
                if not field.valid(me.panel_x, me.panel_y) then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                if not field.solid(me.panel_x, me.panel_y) then
                    c:set_region(nil)
                    h.dim_effect(me.pos, FX.small_puff, me.alliance)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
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

local GATESP_BALL_KIND = new.kind {
    id = "navis/gatesp-cannonball",
    pool = "attack",
    state = { tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.gateman_portal)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.run_while_dimmed = true
            ;(me.state :: { tick: number }).tick = 6
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.blast)
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            battle.play_sound(SFX.cannon)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if c.hit_flags ~= 0 then
                dec_owner_snakes(me)
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: { tick: number }
            s.tick -= 1
            if s.tick == 0 then
                s.tick = 6
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) then
                    dec_owner_snakes(me)
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                c.panel_x, c.panel_y = nx, me.panel_y
                field.highlight(nx, me.panel_y)
                battle.play_sound(SFX.cannon)
            end
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local GATESP_BARREL_FX = new.effect { sprite = SPR.gateman_portal, anim = 0, palette = 0, steps = 40 }

-- =============================================================================
-- 4. PlanetMan Orbiting Wood Planet (`Atk 0x80` `0x080B670C`):
--    `"10-4c"` `anim 0..3`, ALL 4 `Wood` (`elem = 4`), NO status, hovers `40`f on cardinal panel then
--    slides inward at `2` px/f onto `(tx, ty)`.
-- =============================================================================
type PlanetOrbState = { sub: number, tx: number, ty: number, vx: number, vy: number, sliding: boolean, arrived: boolean }

local PLANET_ORB_KIND = new.kind {
    id = "navis/planet-orb",
    pool = "attack",
    state = { sub = "u8", tx = "u8", ty = "u8", vx = "i32", vy = "i32", sliding = "bool", arrived = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local s = me.state :: PlanetOrbState
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.planetman_planet)
            sp.shadow = "ground"
            me.anim, me.anim_loaded = s.sub, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            me.run_while_dimmed = true
            s.sliding = false
            s.arrived = false
            me.timer = 40
            h.dim_effect(me.pos, FX.planet_in, me.alliance)
            battle.play_sound(SFX.planet_spawn)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.wood)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            local s = me.state :: PlanetOrbState
            if c.hit_flags ~= 0 or s.arrived then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if not s.sliding then
                me.timer -= 1
                if me.timer <= 0 then
                    s.sliding = true
                    local ex, ey = field.center(s.tx, s.ty)
                    local dx = ex - me.pos.x
                    local dy = ey - me.pos.y
                    local steps = if dx ~= 0 then 20 else 12
                    s.vx = math.floor(dx / steps)
                    s.vy = math.floor(dy / steps)
                    me.timer = steps
                end
            else
                me.pos = Vec3.new(int.i32(me.pos.x + s.vx), int.i32(me.pos.y + s.vy), me.pos.z)
                me:set_panel_from_coordinates()
                if field.valid(me.panel_x, me.panel_y) then
                    c.panel_x, c.panel_y = me.panel_x, me.panel_y
                end
                me.timer -= 1
                if me.timer <= 0 then
                    s.arrived = true
                    local ex, ey = field.center(s.tx, s.ty)
                    me.pos = Vec3.new(ex, ey, me.pos.z)
                    me.panel_x, me.panel_y = s.tx, s.ty
                    c.panel_x, c.panel_y = s.tx, s.ty
                    c:set_region(regions.single)
                end
            end
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

-- =============================================================================
-- 5. NapalmMan Arcing Heat Shell (`Atk 0x8E` `0x080B85B4`):
--    `"10-5d"` shell arcing to `(tx, ty)` -> `1x1` `Heat` hit + `"14-06"` explosion + `field.break_empty`!
-- =============================================================================
type NapalmShellState = { tx: number, ty: number, vx: number, vy: number, vz: number }

local NAPALM_SHELL_KIND = new.kind {
    id = "navis/napalm-shell",
    pool = "attack",
    state = { tx = "u8", ty = "u8", vx = "i32", vy = "i32", vz = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local s = me.state :: NapalmShellState
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.napalm_shell)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            local sx, sy = field.center(me.panel_x, me.panel_y)
            local ex, ey = field.center(s.tx, s.ty)
            local dx = ex - sx
            local dy = ey - sy
            local steps = math.max(12, math.floor(math.abs(dx) / 0x03_0000))
            s.vx = math.floor(dx / steps)
            s.vy = math.floor(dy / steps)
            s.vz = math.floor(0x01000 * steps)
            me.pos = Vec3.new(sx, sy, 0x18_0000)
            me.timer = steps
            me.run_while_dimmed = true
            battle.play_sound(SFX.cannon)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local s = me.state :: NapalmShellState
            field.highlight(s.tx, s.ty)
            me.pos = Vec3.new(int.i32(me.pos.x + s.vx), int.i32(me.pos.y + s.vy), math.max(0, int.i32(me.pos.z + s.vz)))
            s.vz = int.i32(s.vz - 0x02000)
            me.timer -= 1
            if me.timer <= 0 then
                local ex, ey = field.center(s.tx, s.ty)
                h.dim_hitbox(me, {
                    panel_x = s.tx,
                    panel_y = s.ty,
                    element = 1, -- Fire
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.fire,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                if field.solid(s.tx, s.ty) then
                    h.dim_effect(Vec3.new(ex, ey, 0), FX.napalm_blast, me.alliance)
                    battle.play_sound(SFX.blast)
                    field.break_empty(s.tx, s.ty)
                else
                    h.dim_effect(Vec3.new(ex, ey, 0), FX.splash, me.alliance)
                end
                dec_owner_snakes(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}


return {
    HEATMAN_PILLAR_KIND = HEATMAN_PILLAR_KIND,
    TOAD_NOTE_KIND = TOAD_NOTE_KIND,
    SNAKE_HOLE_KIND = SNAKE_HOLE_KIND,
    GATEMAN_SOLDIER_KIND = GATEMAN_SOLDIER_KIND,
    GATESP_BALL_KIND = GATESP_BALL_KIND,
    GATESP_BARREL_FX = GATESP_BARREL_FX,
    PLANET_ORB_KIND = PLANET_ORB_KIND,
    NAPALM_SHELL_KIND = NAPALM_SHELL_KIND,
}
