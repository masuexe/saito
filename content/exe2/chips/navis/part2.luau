--!strict
-- EXE2 Mega Navi Chips Part 2 + All 4 Giga Gospel Breath Chips (`ChipTable[224..=250, 261..=265]`, 32 chips).
-- Verified instruction-by-instruction against `AE2E` (`bn2.gba`).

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
                    for _, opp in battle.alive_actors(opp_side) do
                        if (opp.panel_x - me.panel_x) * me.facing > 0 then
                            if not best or math.abs(opp.panel_x - me.panel_x) < math.abs(best.panel_x - me.panel_x) then
                                best = opp
                            end
                        end
                    end
                    if best then
                        s.tx, s.ty = best.panel_x, best.panel_y
                        local ex, ey = field.center(s.tx, s.ty)
                        local dx = ex - me.pos.x
                        local dy = ey - me.pos.y
                        local adx = math.floor(math.abs(dx) / 0x10000)
                        local ady = math.floor(math.abs(dy) / 0x10000)
                        local approx_dist = math.max(1, adx + math.floor(ady / 2))
                        local steps = math.max(1, math.ceil(approx_dist / 16))
                        s.vx = math.floor(dx / steps)
                        s.vy = math.floor(dy / steps)
                        me.timer = steps
                    else
                        s.tx = 0
                        s.vx = me.facing * 0x10_0000
                        s.vy = 0
                        me.timer = 16
                    end
                end
            else
                me.pos = Vec3.new(int.i32(me.pos.x + s.vx), int.i32(me.pos.y + s.vy), 0x08_0000)
                me.timer -= 1
                if me.timer <= 0 then
                    if s.tx ~= 0 and field.valid(s.tx, s.ty) then
                        h.dim_hitbox(me, {
                            panel_x = s.tx,
                            panel_y = s.ty,
                            element = 4, -- Wood
                            z = 0x08_0000,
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
                    dec_owner_snakes(me)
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
type PlanetOrbState = { sub: number, tx: number, ty: number, vx: number, vy: number, sliding: boolean }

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

-- =============================================================================
-- 6. PharaohMan Mummy Ratton (`Atk 0x55` `0x080B0128`) & Stone Cube (`Atk 0x62` `0x080B2368`):
-- =============================================================================
type MummyRattonState = { tick: number, turned: boolean, step_dy: number }

local MUMMY_RATTON_KIND = new.kind {
    id = "navis/pharaoh-ratton",
    pool = "attack",
    state = { tick = "u8", turned = "bool", step_dy = "i8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.pharaoh_ratton)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.hp, me.max_hp = 20, 20
            me.run_while_dimmed = true
            local s = me.state :: MummyRattonState
            s.tick = 20
            s.turned = false
            s.step_dy = 0
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack_object, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.blast)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(SFX.mummy_ratton)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            if me:take_damage(0) < 0 then
                me.hp = 0
            end
            me:hit_spark()
            if me.hp <= 0 or c.hit_flags ~= 0 then
                c:set_region(nil)
                if c.hit_flags == 0 then
                    h.dim_effect(me.pos, FX.blast, me.alliance)
                end
                battle.play_sound(SFX.blast)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: MummyRattonState
            s.tick -= 1
            if s.tick == 0 then
                s.tick = 20
                if not s.turned then
                    local tx, ty = h.enemy_target(me.alliance)
                    if tx == me.panel_x and ty ~= me.panel_y then
                        s.turned = true
                        s.step_dy = if ty > me.panel_y then 1 else -1
                    end
                end
                local nx = if s.turned then me.panel_x else me.panel_x + me.facing
                local ny = if s.turned then me.panel_y + s.step_dy else me.panel_y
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

type PharaohCubeState = { dropping: boolean, slide_dir: number, slide_tick: number }

local PHARAOH_CUBE_KIND = new.kind {
    id = "navis/pharaoh-cube",
    pool = "attack",
    state = { dropping = "bool", slide_dir = "i8", slide_tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.cube)
            sp.shadow = "ground"
            me.anim, me.anim_loaded = 3, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x64_0000)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 100, 100
            me:set_damage_word(100)
            me.timer = 6000
            me.run_while_dimmed = true
            local s = me.state :: PharaohCubeState
            s.dropping = true
            s.slide_dir = 0
            s.slide_tick = 0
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
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            local s = me.state :: PharaohCubeState
            if s.dropping then
                field.highlight(me.panel_x, me.panel_y)
                local nz = math.max(0, int.i32(me.pos.z - 0x05_0000))
                me.pos = Vec3.new(me.pos.x, me.pos.y, nz)
                if nz <= 0 then
                    s.dropping = false
                    me.run_while_dimmed = false
                    battle.shake_camera(1, 10)
                    battle.play_sound(SFX.prism_land)
                    h.dim_hitbox(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.breaking,
                        target = collision.hits_both_sides,
                        self_type = collision.attack,
                        damage = 100,
                        stamina = 0,
                        hit_mod = 3,
                    })
                    c:set_region(regions.single)
                end
                c:present()
                me:update_sprite_while_dimmed()
                return
            end
            if me:take_damage(0) < 0 then
                me.hp = 0
            end
            me:hit_spark()
            if battle.over() or me.hp <= 0 or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                obstacle.unregister(me)
                h.dim_effect(me.pos, FX.puff, me.alliance)
                battle.play_sound(SFX.stone_break)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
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
-- 7. Bass Explosion Row Wave (`Atk 0x68` `0x080B3658`):
--    `"10-47"` `anim 1`, `flip = alliance ^ 1`, `z = 10`, spawns a fresh `Atk68` on `x + dir`
--    after `7`f so `10-47 anim 1` restarts cleanly per panel over holes; `Eff00[0x0D]` (`sparks.breaking`)!
-- =============================================================================
local BASS_WAVE_KIND: Kind

BASS_WAVE_KIND = new.kind {
    id = "navis/bass-wave",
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
            sp:load(SPR.bass_explosion)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x0A_0000)
            me.run_while_dimmed = true
            ;(me.state :: { tick: number }).tick = 7
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if c.hit_flags ~= 0 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: { tick: number }
            s.tick -= 1
            if s.tick == 0 then
                local nx = me.panel_x + me.facing
                if field.valid(nx, me.panel_y) then
                    local nxt = battle.spawn(BASS_WAVE_KIND)
                    if nxt then
                        nxt.panel_x, nxt.panel_y = nx, me.panel_y
                        nxt.alliance, nxt.flip = me.alliance, me.flip
                        nxt.element = 0
                        nxt.run_while_dimmed = true
                        nxt:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                    end
                end
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

-- AE2E `Atk66_PharaohCoffin` (`0x080B2F48`): `"10-3d"` (`SpriteHasShadow`, `flip = alliance ^ 1`),
-- drops from `z = 100` to `0` under gravity `-0x2800` (`36`f), shakes `(1, 10)` + `SFX 0x7E`, holds `30`f closed,
-- opens `anim 1` (`5`f) -> `anim 2` (`20`f + outcome), then closes `anim 0` for `30`f!
type PharaohCoffinState = { stage: number, vz: number, close_now: boolean }

local PHARAOH_COFFIN_KIND = new.kind {
    id = "navis/pharaoh-coffin",
    pool = "effect",
    state = { stage = "u8", vz = "i32", close_now = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: PharaohCoffinState
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.pharaoh_coffin)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x64_0000)
            me.run_while_dimmed = true
            s.stage = 0
            s.vz = 0
            s.close_now = false
            me.timer = 0
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local owner = me.related1
            if not owner or not owner.active then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.stage == 0 then
                s.vz = int.i32(s.vz - 0x2800)
                local nz = me.pos.z + s.vz
                if nz <= 0 then
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                    battle.shake_camera(1, 10)
                    battle.play_sound(SFX.prism_land)
                    s.stage = 1
                    me.timer = 30
                else
                    me.pos = Vec3.new(me.pos.x, me.pos.y, int.i32(nz))
                end
            elseif s.stage == 1 then
                me.timer -= 1
                if me.timer <= 0 then
                    me.anim, me.anim_loaded = 1, 0xFF
                    s.stage = 2
                    me.timer = 5
                end
            elseif s.stage == 2 then
                me.timer -= 1
                if me.timer <= 0 then
                    me.anim, me.anim_loaded = 2, 0xFF
                    s.stage = 3
                end
            elseif s.stage == 3 then
                if s.close_now then
                    me.anim, me.anim_loaded = 0, 0xFF
                    s.stage = 4
                    me.timer = 30
                end
            else
                me.timer -= 1
                if me.timer <= 0 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

-- AE2E `Atk61_PharaohLaser` (`0x080B21C0`): `"10-40"` `anim 0` held `50`f (`+96*dir` px ahead of coffin),
-- firing 1-tick dim hitboxes at `col +1..+5` on ticks `{6, 9, 12, 14, 17}`, then `anim 2` (`9`f fade-out).
local PHARAOH_LASER_TICKS: { number } = { 6, 9, 12, 14, 17 }

type PharaohLaserState = { stage: number, step_idx: number, anim_t: number }

local PHARAOH_LASER_KIND = new.kind {
    id = "navis/pharaoh-laser",
    pool = "attack",
    state = { stage = "u8", step_idx = "u8", anim_t = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: PharaohLaserState
        if l == "init" then
            me.visible = true
            local dir = if me.alliance == 0 then 1 else -1
            local sp = me.sprite
            sp:load(SPR.pharaoh_laser)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(int.i32(me.pos.x + dir * 0x60_0000), me.pos.y, 0)
            me.run_while_dimmed = true
            s.stage = 0
            s.step_idx = 0
            s.anim_t = 0
            me.timer = 50
            battle.play_sound(SFX.pharaoh_laser)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if s.stage == 0 then
                s.anim_t += 1
                local next_col = s.step_idx + 1
                if next_col <= 5 and s.anim_t == PHARAOH_LASER_TICKS[next_col] then
                    s.step_idx = next_col
                    local dir = if me.alliance == 0 then 1 else -1
                    local lx = me.panel_x + next_col * dir
                    if field.valid(lx, me.panel_y) then
                        h.dim_hitbox(me, {
                            panel_x = lx,
                            panel_y = me.panel_y,
                            element = 0,
                            z = 0,
                            region = regions.single,
                            hit_effect = nil,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                    end
                end
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 1
                    me.anim, me.anim_loaded = 2, 0xFF
                    me.timer = 9
                end
                if s.anim_t < 18 or s.stage == 1 then
                    me:update_sprite_while_dimmed()
                end
            else
                me.timer -= 1
                me:update_sprite_while_dimmed()
                if me.timer <= 0 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
        else
            me:destroy()
        end
    end,
}

-- AE2E `Eff2E` (`0x080BDAD8`): `"10-45"` `anim 0`, `pal = 0`, `SpriteNoShadow`, `flip = alliance ^ 1`, `z = 0`.
local BASS_CHARGE_KIND = new.kind {
    id = "navis/bass-charge",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        local owner = me.related1
        if l == "init" then
            if not owner or not owner.active then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.bass_charge)
            sp.shadow = "with_sprite"
            sp.palette = 0
            sp:set_flip(bit32.bxor(owner.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me.pos = owner.pos
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if
                not owner
                or not owner.active
                or owner.lifecycle == "destroy"
                or owner.action >= 0x18
                or (owner.state :: { sub_phase: number }).sub_phase >= 3
            then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.pos = owner.pos
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

-- AE2E `Act57_Gospel` (`0x080A4C60`): RGB555 color shaders for Fire / Aqua / Elec / Wood Gospel.
local GOSPEL_SHADERS: { [number]: number } = {
    [1] = 0x0008,
    [2] = 0x2000,
    [3] = 0x0108,
    [4] = 0x0100,
}

-- =============================================================================
-- 8. Gospel Breath Controller (`261..264`, `Dim 0x3D` `0x080C7C88` + `Act 0x57` `0x080A4BBC` + `Atk 0x96` `0x080B9564`):
--    - `gospel_spawn = true`: checks `(2, 2)` & `(1, 2)` (side 0) / `(5, 2)` & `(6, 2)` (side 1).
--    - Spawns `"08-07"` at `(2, 2)` / `(5, 2)` with additive RGB555 color shader (`0x080A4C60`) & 3 body parts,
--      cycling palettes `0..5` every `8`f (`0x080A4EDC`), mosaic appear `15`f (`SFX 0xDE`) -> `30`f idle ->
--      `anim 3` (`40`f open mouth) -> `Atk 0x96` (`navis/gospel-breath`, `180`f cascading `1-3-3` cone,
--      `SFX 0x82` every `15`f) -> `anim 5` (`30`f close mouth) -> mosaic vanish `15`f -> `30`f wait.
-- =============================================================================
type GospelState = { elem: number, stage: number, sfx_t: number, pal_t: number, pal_idx: number }

local function tick_gospel_pal(me: Object, s: GospelState)
    s.pal_t += 1
    if s.pal_t >= 8 then
        s.pal_t = 0
        s.pal_idx = (s.pal_idx + 1) % 6
        me.sprite.palette = s.pal_idx
    end
end

local GOSPEL_CTRL = new.kind {
    id = "navis/gospel-controller",
    pool = "effect",
    state = { elem = "u8", stage = "u8", sfx_t = "u16", pal_t = "u8", pal_idx = "u8" },
    update = h.navi_phases {
        name = "Gospel",
        gospel_spawn = true,
        pre_wait = 30,
        post_wait = 15,
        appear = function(me: Object): boolean
            local s = me.state :: GospelState
            if me.phase_init == 0 then
                local side = me.alliance
                local gx = if side == 0 then 2 else 5
                h.begin_navi(me, SPR.gospel, false, "with_sprite", SFX.navi_appear)
                h.move_navi(me, gx, 2)
                me.sprite.palette = 0
                me.sprite.color_shader = GOSPEL_SHADERS[s.elem] or 0
                me.sprite.mosaic = 15
                h.spawn_gospel_bodies(me)
                s.stage = 0
                s.sfx_t = 0
                s.pal_t = 0
                s.pal_idx = 0
                me.timer = 15
                me.phase_init = 4
            end
            tick_gospel_pal(me, s)
            if s.stage == 0 then
                me.sprite.mosaic = me.timer
                me.timer -= 1
                if me.timer == 0 then
                    me.sprite.mosaic = nil
                    s.stage = 1
                    me.timer = 30
                end
            else
                me.timer -= 1
                if me.timer == 0 then
                    me:update_sprite_while_dimmed()
                    return true
                end
            end
            me:update_sprite_while_dimmed()
            return false
        end,
        leave = function(_me: Object): boolean
            return true
        end,
        effect = function(me: Object)
            local s = me.state :: GospelState
            local side = me.alliance
            local dir = if side == 0 then 1 else -1

            if me.phase_init == 0 then
                me.anim, me.anim_loaded = 3, 0xFF -- `08-07 anim 3`: `40E` open mouth
                s.stage = 0
                s.sfx_t = 0
                me.timer = 40
                me.phase_init = 4
                me:update_sprite_while_dimmed()
                return
            end

            if me.visible then
                tick_gospel_pal(me, s)
            end

            if s.stage == 0 then
                me.timer -= 1
                if me.timer == 0 then
                    local pal = math.clamp(s.elem - 1, 0, 3)
                    local word = int.u32(me.damage + me.stamina * 0x10000)
                    h.spawn_gospel_breath(me, me.panel_x + dir, 2, s.elem, pal, word)
                    s.sfx_t = 0
                    me.timer = 180
                    s.stage = 1
                end
            elseif s.stage == 1 then
                if s.sfx_t % 15 == 0 then
                    battle.play_sound(SFX.flame)
                end
                s.sfx_t += 1
                me.timer -= 1
                if me.timer == 0 then
                    me.anim, me.anim_loaded = 5, 0xFF -- `08-07 anim 5`: close mouth (`30`f hold)
                    me.timer = 30
                    s.stage = 2
                end
            elseif s.stage == 2 then
                me.timer -= 1
                if me.timer == 0 then
                    s.stage = 3
                    me.timer = 0
                end
            elseif s.stage == 3 then
                me.sprite.mosaic = me.timer
                me.timer += 1
                if me.timer >= 15 then
                    me.sprite.mosaic = 15
                    me.visible = false
                    s.stage = 4
                    me.timer = 30
                end
            else
                me.timer -= 1
                if me.timer == 0 then
                    h.end_navi(me)
                    return
                end
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
        end,
    },
}

-- =============================================================================
-- 9. Shared Pack2 Controller (`HeatMan`, `ToadMan`, `ThunMan`, `SnakeMan`, `GateMan`,
--    `GateSP`, `PlanetMn`, `NapalmMn`, `PharoMan`, `Bass`):
-- =============================================================================
type Pack2State = {
    mode: number,
    param: number,
    step_n: number,
    max_steps: number,
    sub_phase: number,
    a1: number,
    a2: number,
    a3: number,
    a4: number,
    a5: number,
    active_snakes: number,
}

local PACK2_SPRITES: { [number]: SpriteAsset } = {
    [1] = SPR.heatman,
    [2] = SPR.toadman,
    [3] = SPR.thunderman,
    [4] = SPR.snakeman,
    [5] = SPR.gateman,
    [6] = SPR.gateman,
    [7] = SPR.planetman,
    [8] = SPR.napalmman,
    [9] = SPR.pharaohman,
    [10] = SPR.bass,
}

local planetman_warp_in = h.appear_warp(SPR.planetman, false, "ground")
local pharaohman_warp_in = h.appear_warp(SPR.pharaohman, false, "ground")
local pack2_warp_out = h.leave_warp()
local pack2_leave_3 = h.leave_anim(3)
local pack2_leave_4 = h.leave_anim(4)

local PACK2_CTRL = new.kind {
    id = "navis/pack2-controller",
    pool = "effect",
    state = {
        mode = "u8",
        param = "u8",
        step_n = "u8",
        max_steps = "u8",
        sub_phase = "u8",
        a1 = "u8",
        a2 = "u8",
        a3 = "u8",
        a4 = "u8",
        a5 = "u8",
        active_snakes = "u8",
    },
    update = h.navi_phases {
        name = "NaviPack2",
        appear = function(me: Object): boolean
            local s = me.state :: Pack2State
            if s.mode == 7 then
                return planetman_warp_in(me)
            elseif s.mode == 9 then
                return pharaohman_warp_in(me)
            end
            local sp = PACK2_SPRITES[s.mode] or SPR.gateman
            if me.phase_init == 0 then
                local shd: "ground" | "with_sprite" = if s.mode == 4 then "with_sprite" else "ground"
                h.begin_navi(me, sp, false, shd, SFX.navi_appear)
                if s.mode == 1 then
                    h.spawn_companion(me, h.COMPANION.HEATMAN_BACK)
                elseif s.mode == 2 then
                    h.spawn_companion(me, h.COMPANION.TOADMAN_LILYPAD)
                    me.anim, me.anim_loaded = 4, 0xFF
                elseif s.mode == 3 then
                    h.spawn_companion(me, h.COMPANION.THUNDERMAN_CLOUD)
                elseif s.mode == 4 then
                    h.spawn_companion(me, h.COMPANION.SNAKEMAN_POT)
                    me.anim, me.anim_loaded = 4, 0xFF
                elseif s.mode == 5 or s.mode == 6 then
                    -- AE2E `Act4C` (`0x080A17EA`) / `Act4D` (`0x080A1A4A`): GateMan warp-in `anim 4` (5f) -> `anim 0` (idle)
                    me.anim, me.anim_loaded = 4, 0xFF
                elseif s.mode == 8 then
                    me.anim, me.anim_loaded = 4, 0xFF
                elseif s.mode == 10 then
                    h.spawn_companion(me, h.COMPANION.BASS_CAPE)
                    me.anim, me.anim_loaded = 4, 0xFF
                end
                h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), FX.warp, me.alliance)
                me.timer = 0
                me.phase_init = 4
            end
            if
                (s.mode == 2 and me.timer == 3)
                or (s.mode == 4 and me.timer == 6)
                or ((s.mode == 5 or s.mode == 6 or s.mode == 8) and me.timer == 5)
                or (s.mode == 10 and me.timer == 4)
            then
                me.anim, me.anim_loaded = 0, 0xFF
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            return me.timer >= (if s.mode == 4 then 36 else 20)
        end,
        leave = function(me: Object): boolean
            local s = me.state :: Pack2State
            if s.mode == 1 or s.mode == 3 or s.mode == 7 or s.mode == 9 then
                return pack2_warp_out(me)
            elseif s.mode == 4 then
                if me.phase_init == 0 then
                    me.anim, me.anim_loaded = 3, 0xFF
                    me.timer = 0
                    me.phase_init = 4
                end
                if me.timer == 6 then
                    me.visible = false
                end
                if me.visible then
                    me:update_sprite_while_dimmed()
                end
                me.timer += 1
                return me.timer >= 21
            elseif s.mode == 8 or s.mode == 10 then
                return pack2_leave_4(me)
            end
            return pack2_leave_3(me)
        end,
        effect = function(me: Object)
            local s = me.state :: Pack2State
            local side = me.alliance
            local opp_side = bit32.bxor(side, 1)
            local dir = if side == 0 then 1 else -1

            if me.phase_init == 0 then
                s.step_n = 0
                s.sub_phase = 0
                s.active_snakes = 0
                if s.mode == 1 then
                    -- AE2E `Act30_HeatMan` (`0x08098E60`): plays `anim 3` (`86`t), spawns `1-3-3` cone at `t = 17, 27, 37`,
                    -- returns to `anim 0` at `t = 86` and holds `50`f (`0x08098EB2`).
                    -- `s.a1` tracks whether column 1 `(x + dir, y)` was solid (hole there blocks entire cone).
                    me.anim, me.anim_loaded = 3, 0xFF
                    s.a1 = 0
                    s.a2 = 0 -- total attack ticks elapsed
                    s.max_steps = 3
                    me.timer = 1
                elseif s.mode == 2 then
                    -- AE2E `Act22_ToadMan` (`0x08093EFA`): `anim 7` (9f windup) -> `anim 8` (singing loop) -> `anim 9` (8f end)
                    me.anim, me.anim_loaded = 7, 0xFF
                    s.max_steps = 1
                    me.timer = 9
                elseif s.mode == 3 then
                    -- ThunMan (`Act38` `0x0809B5C4`): aborts if `x + 3*dir` is off-grid; `anim 3` (5f) -> `anim 4` (cast) -> `anim 5` (5f)
                    local tx = me.panel_x + 3 * dir
                    if tx < 1 or tx > 6 then
                        h.end_navi(me)
                        return
                    end
                    me.anim, me.anim_loaded = 3, 0xFF
                    s.a1 = tx
                    s.max_steps = 3
                    me.timer = 5
                elseif s.mode == 4 then
                    -- SnakeMan Phase 1: collect unoccupied Broken/Missing holes on user's OWN territory!
                    local holes: { number } = {}
                    local start_x, end_x, step_x = if side == 0 then 6 else 1, if side == 0 then 1 else 6, if side == 0 then -1 else 1
                    local x = start_x
                    while (step_x > 0 and x <= end_x) or (step_x < 0 and x >= end_x) do
                        for y = 1, 3 do
                            local p = field.panel(x, y)
                            if p and p.alliance == side and not field.solid(x, y) and h.panel_free_for_navi(me, x, y, false) then
                                table.insert(holes, x * 16 + y)
                            end
                        end
                        x += step_x
                    end
                    s.active_snakes = 0
                    s.max_steps = math.min(#holes, 5)
                    s.a1 = holes[1] or 0
                    s.a2 = holes[2] or 0
                    s.a3 = holes[3] or 0
                    s.a4 = holes[4] or 0
                    s.a5 = holes[5] or 0
                    me.timer = 1
                elseif s.mode == 5 then
                    -- GateMan V1..V3 (`Act4C` `0x080A1850`): opens chest `anim 5` (`0x113`), waits 6f + 1f, dispatches 3/4/5 soldiers!
                    me.anim, me.anim_loaded = 5, 0xFF
                    battle.play_sound(SFX.aura_strip)
                    s.max_steps = s.param
                    s.sub_phase = 0
                    me.timer = 7
                elseif s.mode == 6 then
                    -- GateSP (`Act4D` `0x080A1AB2`): opens chest `anim 5` (8f, `0x113`), extends `"10-57"` `anim 0` barrel (`30`f), fires ball!
                    me.anim, me.anim_loaded = 5, 0xFF
                    battle.play_sound(SFX.aura_strip)
                    s.max_steps = 1
                    s.sub_phase = 0
                    me.timer = 8
                elseif s.mode == 7 then
                    -- PlanetMan: locks target center `(tx, ty)`, plays `SFX 0x98` at `16`f in (`timer == 4` remaining)
                    local tx, ty = me.panel_x, me.panel_y
                    for _, opp in battle.alive_actors(opp_side) do
                        if (opp.panel_x - me.panel_x) * dir > 0 then
                            tx, ty = opp.panel_x, opp.panel_y
                            break
                        end
                    end
                    s.a1, s.a2 = tx, ty
                    local cx, cy = field.center(tx, ty)
                    h.dim_effect(Vec3.new(cx, cy, 0), FX.lock_on, side)
                    s.max_steps = 1
                    me.timer = 16
                elseif s.mode == 8 then
                    -- NapalmMan: shuffle panels in `x + 2*dir .. x + 4*dir`, cap at `5` shells!
                    local cands: { number } = {}
                    for d = 2, 4 do
                        local px = me.panel_x + d * dir
                        if px >= 1 and px <= 6 then
                            for py = 1, 3 do
                                local p = field.panel(px, py)
                                if p and p.kind ~= "missing" then
                                    table.insert(cands, px * 16 + py)
                                end
                            end
                        end
                    end
                    for i = #cands, 2, -1 do
                        local j = (battle.rng_positive() % i) + 1
                        cands[i], cands[j] = cands[j], cands[i]
                    end
                    local n = math.min(#cands, 5)
                    if n == 0 then
                        h.end_navi(me)
                        return
                    end
                    s.max_steps = n
                    s.a1 = cands[1] or 0
                    s.a2 = cands[2] or 0
                    s.a3 = cands[3] or 0
                    s.a4 = cands[4] or 0
                    s.a5 = cands[5] or 0
                    -- AE2E `Act54_NapalmMan` (`0x080A3574`): `anim 7` (20f aim) -> `anim 8` (fire per shell)
                    me.anim, me.anim_loaded = 7, 0xFF
                    me.timer = 20
                elseif s.mode == 9 then
                    -- PharaohMan: coffin at `(x + dir, y)` fizzles if off-grid, hole, or occupied!
                    local cx, cy = me.panel_x + dir, me.panel_y
                    if not h.panel_free_for_navi(me, cx, cy, true) then
                        if field.valid(cx, cy) then
                            local wx, wy = field.center(cx, cy)
                            h.dim_effect(Vec3.new(wx, wy, 0), FX.splash, side)
                        end
                        h.end_navi(me)
                        return
                    end
                    s.a1, s.a2 = cx, cy
                    s.a3 = 0
                    local cf = battle.spawn(PHARAOH_COFFIN_KIND)
                    if cf then
                        cf.related1 = me
                        cf.panel_x, cf.panel_y = cx, cy
                        cf.alliance, cf.flip = side, me.flip
                        cf.run_while_dimmed = true
                        me.related2 = cf
                    end
                    local r = battle.rng_positive() % 16
                    local laser_cap = 12 - s.param -- V1=12, V2=11, V3=10
                    if r < laser_cap then
                        s.sub_phase = 1 -- Laser (`240/270/300` Null)
                        s.max_steps = 1
                    elseif r < 14 then
                        s.sub_phase = 2 -- 2 Mummy Rattons (`100` Null, `20` HP)
                        s.max_steps = 2
                    else
                        s.sub_phase = 3 -- Pharaoh Stone Cube (`100` Null + `100` HP obstacle)
                        s.max_steps = 1
                    end
                    me.timer = 91
                else
                    -- Bass V1/V2/V3 (`Act3F` `0x0809DAB2`): `anim 5` (`9`f) -> `Eff2E` `60`f charge -> `anim 7` (`15`f) -> `anim 8` (`20` waves)
                    me.anim, me.anim_loaded = 5, 0xFF
                    s.sub_phase = 0
                    s.max_steps = 20
                    me.timer = 9
                end
                me.phase_init = 4
                return
            end

            me.timer -= 1
            if me.timer > 0 then
                me:update_sprite_while_dimmed()
                return
            end

            if s.mode == 1 then
                -- HeatMan (`Act30` `0x08098E70..0x08098EC8` + `Atk53` `0x080AFA08`):
                -- `anim 3` (`86`t) with `1 -> 3 -> 3` flame pillars at `t = 17, 27, 37`, then `anim 0` for `50`f.
                s.a2 += 1
                local t = s.a2
                if t == 17 or (s.a1 == 1 and (t == 27 or t == 37)) then
                    local col_step = if t == 17 then 1 elseif t == 27 then 2 else 3
                    local cx = me.panel_x + col_step * dir
                    if cx >= 1 and cx <= 6 then
                        local y_min = if col_step == 1 then me.panel_y elseif col_step == 2 then math.max(1, me.panel_y - 1) else 1
                        local y_max = if col_step == 1 then me.panel_y elseif col_step == 2 then math.min(3, me.panel_y + 1) else 3
                        local any_hit = false
                        for py = y_min, y_max do
                            if field.solid(cx, py) then
                                any_hit = true
                                local pl = battle.spawn(HEATMAN_PILLAR_KIND)
                                if pl then
                                    pl.panel_x, pl.panel_y = cx, py
                                    pl.alliance, pl.flip = side, me.flip
                                    pl.element = 1 -- Fire
                                    pl.run_while_dimmed = true
                                    pl:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                                end
                            end
                        end
                        if any_hit then
                            if col_step == 1 then
                                s.a1 = 1
                            end
                            battle.play_sound(SFX.heat_pillar)
                        end
                    end
                elseif t == 86 then
                    me.anim, me.anim_loaded = 0, 0xFF
                elseif t >= 136 then
                    h.end_navi(me)
                    return
                end
                me.timer = 1
            elseif s.mode == 2 then
                -- ToadMan (`Act22` `0x08093F10`): `anim 8` singing -> spawn `45°` cone homing note -> `anim 9` end
                if s.step_n == 0 then
                    s.step_n = 1
                    me.anim, me.anim_loaded = 8, 0xFF
                    me.timer = 10
                elseif s.step_n == 1 then
                    s.step_n = 2
                    s.a1 = 0
                    local sx = me.panel_x + dir
                    if field.valid(sx, me.panel_y) then
                        local best_idx = 0
                        local best_dx = 99
                        for i, opp in battle.alive_actors(opp_side) do
                            local dx = (opp.panel_x - me.panel_x) * dir
                            local dy = math.abs(opp.panel_y - me.panel_y)
                            if dx > 0 and dy <= dx and dx < best_dx then
                                best_dx = dx
                                best_idx = i
                            end
                        end
                        local sy = me.panel_y
                        if best_idx > 0 then
                            local tgt = battle.alive_actors(opp_side)[best_idx]
                            if tgt then
                                if tgt.panel_y > sy then
                                    sy += 1
                                elseif tgt.panel_y < sy then
                                    sy -= 1
                                end
                            end
                        end
                        local note = battle.spawn(TOAD_NOTE_KIND)
                        if note and note.active then
                            note.related1 = me
                            note.panel_x, note.panel_y = sx, sy
                            note.alliance, note.flip = side, me.flip
                            note.element = 3 -- Elec
                            note.run_while_dimmed = true
                            note:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                            local ns = note.state :: ToadNoteState
                            ns.has_lock = best_idx > 0
                            ns.lock_side = opp_side
                            ns.lock_slot = best_idx
                            s.active_snakes = 1
                        end
                    end
                    me.timer = 1
                elseif s.step_n == 2 then
                    s.a1 += 1
                    if (s.a1 < 40 or s.active_snakes > 0) and s.a1 < 120 then
                        me.timer = 1
                    else
                        s.step_n = 3
                        me.anim, me.anim_loaded = 9, 0xFF
                        me.timer = 8
                    end
                else
                    me.anim, me.anim_loaded = 0, 0xFF
                    h.end_navi(me)
                    return
                end
            elseif s.mode == 3 then
                -- ThunMan (`Act38` `0x0809B5D6`): `anim 4` lightning cast (3 bolts, 20f apart) -> `anim 5` (5f recover) -> `anim 0` (30f hold)
                if s.sub_phase == 0 then
                    s.sub_phase = 1
                    me.anim, me.anim_loaded = 4, 0xFF
                end
                if s.sub_phase == 1 then
                    s.step_n += 1
                    if s.step_n <= 3 then
                        local tx = s.a1
                        local py = s.step_n
                        field.highlight(tx, py)
                        local wx, wy = field.center(tx, py)
                        h.dim_effect(Vec3.new(wx, wy, 0), FX.thunder_bolt, side)
                        -- AE2E `Atk5D_ThunderManBolt` (`0x080B11D8`, Mask `0x33 = 0x80010020`):
                        -- inflicts 180f Step-Shock (`obj+0x2E |= 0x1000`, not EXE6 Bubble).
                        h.dim_hitbox(me, {
                            panel_x = tx,
                            panel_y = py,
                            element = 3, -- Elec
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.elec,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                            bug = 0x20,
                        })
                        field.break_empty(tx, py)
                        battle.play_sound(SFX.lightning)
                        me.timer = 20
                    else
                        s.sub_phase = 2
                        me.anim, me.anim_loaded = 5, 0xFF
                        me.timer = 5
                    end
                elseif s.sub_phase == 2 then
                    s.sub_phase = 3
                    me.anim, me.anim_loaded = 0, 0xFF
                    me.timer = 30
                else
                    h.end_navi(me)
                    return
                end
            elseif s.mode == 4 then
                -- SnakeMan (`Act2A` `0x08096704..0x080968B0`):
                --   sub_phase 0: spawn hole snakes up to 3/wave, sync on `active_snakes == 0`, start `anim 3` (`6`f) duck
                --   sub_phase 1: teleport + hide SnakeMan + pot `anim 2` + `23`f wait
                --   sub_phase 2: reveal + `anim 8` (`5`f, `SFX 0x89`, hits on ticks 1, 2, 4)
                --   sub_phase 3: tick `anim 8` (`1..5`) -> `anim 9` loop `40`f
                --   sub_phase 4: `anim 10` (`5`f) -> restore pot `anim 0` -> end
                if s.sub_phase == 0 then
                    if s.active_snakes > 0 then
                        me.timer = 1
                        me:update_sprite_while_dimmed()
                        return
                    end
                    if s.step_n < s.max_steps then
                        local wave = 0
                        while s.step_n < s.max_steps and wave < 3 do
                            s.step_n += 1
                            wave += 1
                            local pk = if s.step_n == 1
                                then s.a1
                                elseif s.step_n == 2 then s.a2
                                elseif s.step_n == 3 then s.a3
                                elseif s.step_n == 4 then s.a4
                                else s.a5
                            local hx, hy = math.floor(pk / 16), pk % 16
                            local sn = battle.spawn(SNAKE_HOLE_KIND)
                            if sn then
                                sn.related1 = me
                                sn.panel_x, sn.panel_y = hx, hy
                                sn.alliance, sn.flip = side, me.flip
                                sn.element = 4
                                sn.run_while_dimmed = true
                                sn:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                                s.active_snakes += 1
                            end
                        end
                        me.timer = 1
                        me:update_sprite_while_dimmed()
                        return
                    end
                    local px, py = 0, 0
                    for _, opp in battle.alive_actors(opp_side) do
                        for _, d in { 3, 2, 1 } do
                            local cand_x = opp.panel_x - d * dir
                            local cand_y = opp.panel_y
                            if field.valid(cand_x, cand_y) then
                                local cp = field.panel(cand_x, cand_y)
                                if cp and cp.alliance == side and h.panel_free_for_navi(me, cand_x, cand_y, false) then
                                    px, py = cand_x, cand_y
                                    break
                                end
                            end
                        end
                        if px ~= 0 then
                            break
                        end
                    end
                    if px == 0 then
                        h.end_navi(me)
                        return
                    end
                    s.a1, s.a2 = px, py
                    me.anim, me.anim_loaded = 3, 0xFF
                    s.sub_phase = 1
                    me.timer = 6
                elseif s.sub_phase == 1 then
                    h.move_navi(me, s.a1, s.a2)
                    me.visible = false
                    local pot = me.related2
                    if pot and pot.active then
                        pot.anim, pot.anim_loaded = 2, 0xFF
                    end
                    battle.play_sound(SFX.warp)
                    s.sub_phase = 2
                    me.timer = 23
                elseif s.sub_phase == 2 then
                    me.visible = true
                    me.anim, me.anim_loaded = 8, 0xFF
                    battle.play_sound(SFX.snake_shot)
                    s.sub_phase = 3
                    s.step_n = 0
                    s.a3 = 0
                    me.timer = 1
                elseif s.sub_phase == 3 then
                    s.step_n += 1
                    if s.step_n == 1 or s.step_n == 2 or s.step_n == 4 then
                        s.a3 += 1
                        local sx = me.panel_x + s.a3 * dir
                        local sy = me.panel_y
                        if field.valid(sx, sy) then
                            h.dim_hitbox(me, {
                                panel_x = sx,
                                panel_y = sy,
                                element = 4, -- Wood
                                z = 0x18_0000,
                                region = regions.single,
                                hit_effect = sparks.wood,
                                target = collision.hits_navis,
                                self_type = collision.attack,
                                damage = me.damage,
                                stamina = me.stamina,
                                hit_mod = 1,
                            })
                        end
                    end
                    if s.step_n < 5 then
                        me.timer = 1
                    else
                        me.anim, me.anim_loaded = 9, 0xFF
                        s.sub_phase = 4
                        me.timer = 40
                    end
                elseif s.sub_phase == 4 then
                    me.anim, me.anim_loaded = 10, 0xFF
                    s.sub_phase = 5
                    me.timer = 5
                else
                    local pot = me.related2
                    if pot and pot.active then
                        pot.anim, pot.anim_loaded = 0, 0xFF
                    end
                    h.end_navi(me)
                    return
                end
            elseif s.mode == 5 then
                -- GateMan V1..V3 (`Act4C` `0x080A1878..0x080A18FE`):
                --   sub_phase 0: spawn `3 / 4 / 5` `"10-55"` soldiers (`20`f apart) -> wait `30`f
                --   sub_phase 1: close chest `anim 7` (8f) -> wait `30`f
                --   sub_phase 2: leave
                if s.sub_phase == 0 then
                    s.step_n += 1
                    local sol = battle.spawn(GATEMAN_SOLDIER_KIND)
                    if sol then
                        sol.panel_x, sol.panel_y = me.panel_x, me.panel_y
                        sol.alliance, sol.flip = side, me.flip
                        sol.element = 0
                        sol.run_while_dimmed = true
                        sol:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                    end
                    if s.step_n >= s.max_steps then
                        s.sub_phase = 1
                        me.timer = 30
                    else
                        me.timer = 20
                    end
                elseif s.sub_phase == 1 then
                    me.anim, me.anim_loaded = 7, 0xFF
                    s.sub_phase = 2
                    me.timer = 30
                else
                    h.end_navi(me)
                    return
                end
            elseif s.mode == 6 then
                -- GateSP (`Act4D` `0x080A1AD4`):
                --   sub_phase 0: spawn `"10-57"` `anim 0` barrel (40f, `flip = alliance ^ 1`), wait 30f
                --   sub_phase 1: fire `"10-57"` `anim 1` cannonball (`6`f/panel over holes), wait 10f
                --   sub_phase 2: close chest `anim 7` (8f), wait 20f -> leave
                if s.sub_phase == 0 then
                    h.dim_effect(me.pos, GATESP_BARREL_FX, bit32.bxor(side, 1))
                    s.sub_phase = 1
                    me.timer = 30
                elseif s.sub_phase == 1 then
                    s.a1 = 0
                    local sx = me.panel_x + dir
                    if field.valid(sx, me.panel_y) then
                        local ball = battle.spawn(GATESP_BALL_KIND)
                        if ball and ball.active then
                            ball.related1 = me
                            ball.panel_x, ball.panel_y = sx, me.panel_y
                            ball.alliance, ball.flip = side, me.flip
                            ball.element = 0
                            ball.run_while_dimmed = true
                            ball:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                            s.active_snakes = 1
                        end
                    end
                    s.sub_phase = 2
                    me.timer = 1
                elseif s.sub_phase == 2 then
                    s.a1 += 1
                    if s.active_snakes > 0 and s.a1 < 120 then
                        me.timer = 1
                    else
                        s.sub_phase = 3
                        me.timer = 20
                    end
                elseif s.sub_phase == 3 then
                    me.anim, me.anim_loaded = 7, 0xFF
                    s.sub_phase = 4
                    me.timer = 8
                elseif s.sub_phase == 4 then
                    me.anim, me.anim_loaded = 0, 0xFF
                    s.sub_phase = 5
                    me.timer = 12
                else
                    h.end_navi(me)
                    return
                end
            elseif s.mode == 7 then
                -- PlanetMan: SFX `0x98` at `16`f -> `4`f finish lock-on -> 4 planets + `120`f (`0x78`) hold!
                if s.sub_phase == 0 then
                    s.sub_phase = 1
                    battle.play_sound(SFX.planet_lock)
                    me.timer = 4
                elseif s.sub_phase == 1 then
                    s.sub_phase = 2
                    local tx, ty = s.a1, s.a2
                    local offs = { { 0, -1 }, { 1, 0 }, { 0, 1 }, { -1, 0 } }
                    for i, off in offs do
                        local px, py = tx + off[1], ty + off[2]
                        if h.panel_free_for_navi(me, px, py, true) then
                            local orb = battle.spawn(PLANET_ORB_KIND)
                            if orb then
                                orb.panel_x, orb.panel_y = px, py
                                orb.alliance, orb.flip = side, me.flip
                                orb.element = 4 -- Wood for ALL 4 planets!
                                orb.run_while_dimmed = true
                                orb:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                                local os = orb.state :: PlanetOrbState
                                os.sub = i - 1
                                os.tx, os.ty = tx, ty
                            end
                        end
                    end
                    me.timer = 120
                else
                    h.end_navi(me)
                    return
                end
            elseif s.mode == 8 then
                -- NapalmMan (`Act54` `0x080A35A2`): up to 5 arcing `Heat` shells (`10`f apart, `anim 8` recoil) -> wait landing -> `anim 0` `30`f hold!
                if s.sub_phase == 0 then
                    s.step_n += 1
                    if s.step_n <= s.max_steps then
                        me.anim, me.anim_loaded = 8, 0xFF
                        local pk = if s.step_n == 1
                            then s.a1
                            elseif s.step_n == 2 then s.a2
                            elseif s.step_n == 3 then s.a3
                            elseif s.step_n == 4 then s.a4
                            else s.a5
                        local tx, ty = math.floor(pk / 16), pk % 16
                        local sh = battle.spawn(NAPALM_SHELL_KIND)
                        if sh and sh.active then
                            sh.related1 = me
                            sh.panel_x, sh.panel_y = me.panel_x, me.panel_y
                            sh.alliance, sh.flip = side, me.flip
                            sh.element = 1 -- Fire
                            sh.run_while_dimmed = true
                            sh:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                            local ss = sh.state :: NapalmShellState
                            ss.tx, ss.ty = tx, ty
                            s.active_snakes += 1
                        end
                        if s.step_n >= s.max_steps then
                            s.sub_phase = 1
                            s.a1 = 0
                            me.timer = 1
                        else
                            me.timer = 10
                        end
                    else
                        s.sub_phase = 1
                        s.a1 = 0
                        me.timer = 1
                    end
                elseif s.sub_phase == 1 then
                    s.a1 += 1
                    if s.active_snakes > 0 and s.a1 < 120 then
                        me.timer = 1
                    else
                        s.sub_phase = 2
                        me.anim, me.anim_loaded = 0, 0xFF
                        me.timer = 30
                    end
                else
                    h.end_navi(me)
                    return
                end
            elseif s.mode == 9 then
                -- PharaohMan: 3-outcome coffin (`91`f open -> outcome -> `30`f close -> warp-out)!
                if s.a3 == 1 then
                    h.end_navi(me)
                    return
                end
                local cx, cy = s.a1, s.a2
                s.step_n += 1
                if s.sub_phase == 1 then
                    if s.step_n == 1 then
                        local lsr = battle.spawn(PHARAOH_LASER_KIND)
                        if lsr then
                            lsr.panel_x, lsr.panel_y = cx, cy
                            lsr.alliance, lsr.flip = side, me.flip
                            lsr.element = 0
                            lsr.run_while_dimmed = true
                            lsr:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                        end
                        me.timer = 59
                    else
                        local cf = me.related2
                        if cf and cf.active then
                            (cf.state :: PharaohCoffinState).close_now = true
                        end
                        s.a3 = 1
                        me.timer = 30
                    end
                elseif s.sub_phase == 2 then
                    if s.step_n <= 2 then
                        local rx = cx + dir
                        if field.valid(rx, cy) and field.solid(rx, cy) then
                            local rat = battle.spawn(MUMMY_RATTON_KIND)
                            if rat then
                                rat.panel_x, rat.panel_y = rx, cy
                                rat.alliance, rat.flip = side, me.flip
                                rat.element = 0
                                rat.run_while_dimmed = true
                                rat:set_damage_word(int.u32(100 + me.stamina * 0x10000))
                            end
                        end
                        me.timer = 20
                    else
                        local cf = me.related2
                        if cf and cf.active then
                            (cf.state :: PharaohCoffinState).close_now = true
                        end
                        s.a3 = 1
                        me.timer = 30
                    end
                else
                    if s.step_n == 1 then
                        local sx = cx + dir
                        if h.panel_free_for_navi(me, sx, cy, true) then
                            local cb = battle.spawn(PHARAOH_CUBE_KIND)
                            if cb then
                                cb.panel_x, cb.panel_y = sx, cy
                                cb.alliance = side
                                cb.run_while_dimmed = true
                                obstacle.register(cb, side, 0)
                            end
                        end
                        me.timer = 20
                    else
                        local cf = me.related2
                        if cf and cf.active then
                            (cf.state :: PharaohCoffinState).close_now = true
                        end
                        s.a3 = 1
                        me.timer = 30
                    end
                end
            else
                -- Bass (`Act3F` `0x0809DABC..0x0809DBBC`): `anim 5` -> `60`f charge (`SFX 0x8F` @ 0, 34) -> `15`f windup (`anim 7`) -> `8`f delay -> `20` waves (`anim 8`) -> `30`f hold!
                if s.sub_phase == 0 then
                    local chg = battle.spawn(BASS_CHARGE_KIND)
                    if chg then
                        chg.related1 = me
                        chg.panel_x, chg.panel_y = me.panel_x, me.panel_y
                        chg.alliance = side
                        chg.run_while_dimmed = true
                    end
                    battle.play_sound(SFX.barrier)
                    s.sub_phase = 1
                    me.timer = 34
                elseif s.sub_phase == 1 then
                    battle.play_sound(SFX.barrier)
                    s.sub_phase = 2
                    me.timer = 26
                elseif s.sub_phase == 2 then
                    s.sub_phase = 3
                    me.anim, me.anim_loaded = 7, 0xFF
                    me.timer = 15
                elseif s.sub_phase == 3 then
                    s.sub_phase = 4
                    me.anim, me.anim_loaded = 8, 0xFF
                    me.timer = 8
                elseif s.sub_phase == 4 then
                    s.step_n += 1
                    battle.play_sound(SFX.bass_shot)
                    battle.shake_camera(1, 10)
                    local sx = me.panel_x + dir
                    local sy = (battle.rng_positive() % 3) + 1
                    if field.valid(sx, sy) then
                        local wv = battle.spawn(BASS_WAVE_KIND)
                        if wv then
                            wv.panel_x, wv.panel_y = sx, sy
                            wv.alliance, wv.flip = side, me.flip
                            wv.element = 0
                            wv.run_while_dimmed = true
                            wv:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                        end
                    end
                    if s.step_n < 20 then
                        me.timer = if bit32.btest(battle.rng_positive(), 2) then 12 else 8
                    else
                        me.anim, me.anim_loaded = 0, 0xFF
                        s.sub_phase = 5
                        me.timer = 30
                    end
                else
                    h.end_navi(me)
                    return
                end
            end
            me:update_sprite_while_dimmed()
        end,
    },
}

local function pack2_hook(mode: number, param: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = h.spawn_navi_ctrl(PACK2_CTRL, user, spec)
        if o then
            local s = o.state :: Pack2State
            s.mode = mode
            s.param = param
        end
        return o
    end
end

local function gospel_hook(elem: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = h.spawn_navi_ctrl(GOSPEL_CTRL, user, spec)
        if o then
            (o.state :: GospelState).elem = elem
        end
        return o
    end
end

local function make_navi_chip(
    code: string,
    elem: ElementName,
    cls: "mega" | "giga",
    rarity: number,
    mb: number,
    damage: number,
    hook: (user: Object, spec: DimmingChipSpec) -> Object?
): Chip
    return {
        codes = { code, "*" },
        element = elem,
        family = "summon",
        class = cls,
        rarity = rarity,
        mb = mb,
        damage = damage,
        hit_param = 0,
        lockout = 0,
        flags = h.NAVI_FLAGS,
        dimming = hook,
    }
end

return {
    heatman = make_navi_chip("H", "fire", "mega", 2, 64, 100, pack2_hook(1, 0)),
    heatmanv2 = make_navi_chip("H", "fire", "mega", 3, 80, 130, pack2_hook(1, 0)),
    heatmanv3 = make_navi_chip("H", "fire", "mega", 4, 96, 160, pack2_hook(1, 0)),
    toadman = make_navi_chip("T", "elec", "mega", 2, 28, 100, pack2_hook(2, 0)),
    toadmanv2 = make_navi_chip("T", "elec", "mega", 3, 48, 140, pack2_hook(2, 0)),
    toadmanv3 = make_navi_chip("T", "elec", "mega", 4, 68, 180, pack2_hook(2, 0)),
    thunman = make_navi_chip("T", "elec", "mega", 2, 30, 80, pack2_hook(3, 0)),
    thunmanv2 = make_navi_chip("T", "elec", "mega", 3, 60, 130, pack2_hook(3, 0)),
    thunmanv3 = make_navi_chip("T", "elec", "mega", 4, 90, 180, pack2_hook(3, 0)),
    snakeman = make_navi_chip("S", "wood", "mega", 2, 25, 30, pack2_hook(4, 0)),
    snakemnv2 = make_navi_chip("S", "wood", "mega", 3, 50, 40, pack2_hook(4, 0)),
    snakemnv3 = make_navi_chip("S", "wood", "mega", 4, 75, 50, pack2_hook(4, 0)),
    gateman = make_navi_chip("G", "null", "mega", 2, 24, 40, pack2_hook(5, 3)),
    gatemanv2 = make_navi_chip("G", "null", "mega", 3, 40, 40, pack2_hook(5, 4)),
    gatemanv3 = make_navi_chip("G", "null", "mega", 4, 56, 40, pack2_hook(5, 5)),
    gatesp = make_navi_chip("G", "null", "mega", 4, 50, 300, pack2_hook(6, 0)),
    planetmn = make_navi_chip("P", "wood", "mega", 4, 64, 70, pack2_hook(7, 0)),
    plnetmnv2 = make_navi_chip("P", "wood", "mega", 4, 80, 80, pack2_hook(7, 0)),
    plnetmnv3 = make_navi_chip("P", "wood", "mega", 4, 96, 90, pack2_hook(7, 0)),
    napalmmn = make_navi_chip("N", "fire", "mega", 4, 48, 220, pack2_hook(8, 0)),
    naplmmnv2 = make_navi_chip("N", "fire", "mega", 4, 64, 240, pack2_hook(8, 0)),
    naplmmnv3 = make_navi_chip("N", "fire", "mega", 4, 80, 260, pack2_hook(8, 0)),
    pharoman = make_navi_chip("P", "null", "mega", 4, 32, 240, pack2_hook(9, 0)),
    pharomnv2 = make_navi_chip("P", "null", "mega", 4, 48, 270, pack2_hook(9, 1)),
    pharomnv3 = make_navi_chip("P", "null", "mega", 4, 64, 300, pack2_hook(9, 2)),
    bass = make_navi_chip("F", "null", "mega", 4, 96, 50, pack2_hook(10, 0)),
    bassv2 = make_navi_chip("F", "null", "mega", 4, 96, 60, pack2_hook(10, 1)),
    bassv3 = make_navi_chip("X", "null", "mega", 4, 96, 70, pack2_hook(10, 2)),
    -- 4 Giga Gospel Breath Chips (`ChipTable[261..=264]`)
    firegspl = make_navi_chip("X", "fire", "giga", 4, 96, 600, gospel_hook(1)),
    aquagspl = make_navi_chip("X", "aqua", "giga", 4, 96, 600, gospel_hook(2)),
    elecgspl = make_navi_chip("X", "elec", "giga", 4, 96, 600, gospel_hook(3)),
    woodgspl = make_navi_chip("X", "wood", "giga", 4, 96, 600, gospel_hook(4)),
}
