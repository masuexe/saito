--!strict
-- EXE3 Navi Chips Part 2 (36 chips, ROM-verified against A6BE `bn3.gba`):
--   DesrtMan V1-V5, FlamMan V1-V5, DrillMan V1-V5, MetalMan V1-V5,
--   KingMan V1-V5, DarkMan V1-V5, JapanMan V1-V5, Punk.

local api = require("../../rules/api")
local collision = require("../../rules/collision")
local dimming_chips = require("@exelib/dimming")
local h = require("./helpers")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")
local statuses = require("../../rules/status")

-- =============================================================================
-- 10. DesrtMan (V1-V5, 0x0F7..0x0FB): A6BE Actor 0x28 (0x080C0E60) -> Atk 0x4B.
--     Emerges on user panel (SFX 0x11B, aborts on hole!), spawns 2 Sand Fist
--     projectiles at (x+dir, y-1) and (x+dir, y+1) if solid, supports Down/Up+A
--     diagonal aiming (SFX 0xC8), turns every crossed solid panel to SAND, and
--     deals piercing non-breaking damage (`collision.piercing`, hit_mod=3).
-- =============================================================================
type DesrtFistState = {
    upper: boolean,
    mode: number, -- 0=windup, 1=flying
    tick: number,
    diag: number, -- 0=straight, +1=down, -1=up
    hit_done: boolean,
}

local DESRT_FIST_KIND = new.kind {
    id = "navis/desrtman-fist",
    pool = "attack",
    state = { upper = "bool", mode = "u8", tick = "u8", diag = "i8", hit_done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: DesrtFistState
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.DESRTMAN_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = if s.upper then 9 else 10, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.mode = 0
            s.tick = 0
            s.diag = 0
            s.hit_done = false
            field.set_type(me.panel_x, me.panel_y, "sand")
            battle.play_sound(h.SAND_EMERGE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: DesrtFistState
            if field.solid(me.panel_x, me.panel_y) then
                field.set_type(me.panel_x, me.panel_y, "sand")
            end
            if s.mode == 0 then
                -- Poll diagonal aim command during 20f windup.
                local owner = battle.player(me.alliance)
                if owner and s.diag == 0 and owner:dimmed_held("a") then
                    if s.upper and owner:dimmed_held("down") then
                        s.diag = 1
                        battle.play_sound(h.GAUGE_FULL_SOUND)
                    elseif not s.upper and owner:dimmed_held("up") then
                        s.diag = -1
                        battle.play_sound(h.GAUGE_FULL_SOUND)
                    end
                end
                s.tick += 1
                if s.tick >= 20 then
                    s.mode = 1
                    s.tick = 0
                    me.anim, me.anim_loaded = if s.upper then 6 else 7, 0xFF
                    battle.play_sound(h.CLAW_SOUND)
                    if not me:create_collision() then
                        me:set_lifecycle("destroy")
                        return
                    end
                    me:setup_collision(collision.piercing, collision.hits_navis, 3)
                    me.collision.hits_while_dimmed = true
                    me.collision:set_hit_effect(sparks.impact)
                    me.collision:set_region(regions.single)
                    me.collision:present()
                end
            else
                if me.has_collision then
                    local c = me.collision
                    c:remove()
                    me:hit_spark()
                    if c.hit_flags ~= 0 then
                        s.hit_done = true
                        c:set_region(nil)
                    end
                end
                local vx = if s.diag ~= 0 then 0x04_4999 else 0x05_0000
                local vy = if s.diag ~= 0 then 0x02_9290 * s.diag else 0
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + vx * me.facing), int.i32(p.y + vy), p.z)
                me:set_panel_from_coordinates()
                if not field.valid(me.panel_x, me.panel_y) then
                    if me.has_collision then
                        me.collision:set_region(nil)
                    end
                    me:set_lifecycle("destroy")
                    return
                end
                if field.solid(me.panel_x, me.panel_y) then
                    field.set_type(me.panel_x, me.panel_y, "sand")
                end
                if me.has_collision then
                    me.collision.panel_x, me.collision.panel_y = me.panel_x, me.panel_y
                    if not s.hit_done then
                        me.collision:present()
                    end
                end
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type DesrtState = { spawned: boolean }

local DESRTMAN_KIND = new.kind {
    id = "navis/desrtman-controller",
    pool = "effect",
    state = { spawned = "bool" },
    update = h.navi_phases {
        name = "DesrtMan",
        appear = h.appear_desrtman(),
        effect = function(me: Object)
            local s = me.state :: DesrtState
            if me.phase_init == 0 then
                h.set_navi_anim(me, 2)
                me.timer = 0
                s.spawned = true
                local fx = me.panel_x + me.facing
                for _, info in { { dy = -1, upper = true }, { dy = 1, upper = false } } do
                    local fy = me.panel_y + info.dy
                    if field.valid(fx, fy) and field.solid(fx, fy) then
                        local fist = battle.spawn(DESRT_FIST_KIND)
                        if fist then
                            fist.panel_x, fist.panel_y = fx, fy
                            fist.alliance, fist.flip = me.alliance, me.flip
                            fist.run_while_dimmed = true
                            fist:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            ;(fist.state :: DesrtFistState).upper = info.upper
                        end
                    end
                end
                me.phase_init = 4
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 56 then
                h.end_navi(me)
            end
        end,
        leave = h.leave_desrtman(),
    },
}

-- =============================================================================
-- 11. FlamMan (V1-V5, 0x101..0x105): A6BE Actor 0x3B (0x080C6038) -> Atk 0x6A.
--     Checks user solid panel, spawns Up/Down-steerable 1-panel Fire Pillar trail
--     (`10-22`, SFX 0x80) starting at `(x+dir, y)` advancing every 18f (stops at
--     holes!), plus B-held command mode expanding into 3-panel & 5-panel waves!
-- =============================================================================
type FlamPillarState = { ticks: number }

local FLAM_PILLAR_KIND = new.kind {
    id = "navis/flamman-pillar",
    pool = "attack",
    state = { ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.FIRE_PILLAR_SPRITE)
            sprite.shadow = "hidden"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            ;(me.state :: FlamPillarState).ticks = 24
            h.dim_hitbox(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 1, -- fire
                z = 0x10_0000,
                region = regions.single,
                hit_effect = sparks.fire,
                target = collision.hits_navis,
                self_type = collision.piercing,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 3,
            })
            battle.play_sound(h.DAMAGE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: FlamPillarState
            if s.ticks == 16 then
                me.anim, me.anim_loaded = 1, 0xFF
            elseif s.ticks == 8 then
                me.anim, me.anim_loaded = 2, 0xFF
            end
            s.ticks -= 1
            if s.ticks <= 0 then
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type FlamState = {
    aborted: boolean,
    cmd_mode: boolean,
    stopped: boolean,
    cur_x: number,
    cur_y: number,
    wave: number,
}

local function spawn_flam_pillar(owner: Object, px: number, py: number): boolean
    if not field.valid(px, py) or not field.solid(px, py) then
        return false
    end
    local o = battle.spawn(FLAM_PILLAR_KIND)
    if o then
        o.panel_x, o.panel_y = px, py
        o.alliance, o.flip = owner.alliance, owner.flip
        o.element = 1
        o.run_while_dimmed = true
        o:set_damage_word(int.u32(bit32.bor(owner.damage, bit32.lshift(owner.stamina, 16))))
    end
    return true
end

local FLAMMAN_KIND = new.kind {
    id = "navis/flamman-controller",
    pool = "effect",
    state = { aborted = "bool", cmd_mode = "bool", stopped = "bool", cur_x = "i8", cur_y = "i8", wave = "u8" },
    update = h.navi_phases {
        name = "FlamMan",
        appear = h.appear_shader(h.FLAMMAN_SPRITE, 5, 6, 0, 32, function(me: Object, t: number)
            if t == 0 then
                (me.state :: FlamState).cmd_mode = false
            end
            local owner = battle.player(me.alliance)
            if owner and owner:dimmed_held("b") then
                (me.state :: FlamState).cmd_mode = true
            end
        end),
        effect = function(me: Object)
            local s = me.state :: FlamState
            if me.phase_init == 0 then
                me.timer = 0
                s.aborted = not h.user_panel_solid(me)
                if s.aborted then
                    h.end_navi(me)
                    return
                end
                h.set_navi_anim(me, 3)
                s.stopped = false
                s.cur_x = me.panel_x + me.facing
                s.cur_y = me.panel_y
                s.wave = 0
                me.phase_init = 4
            end
            local owner = battle.player(me.alliance)
            if me.timer < 21 and owner and owner:dimmed_held("b") then
                s.cmd_mode = true
            end
            if me.timer == 21 then
                h.set_navi_anim(me, 4)
            elseif me.timer == 37 then
                h.set_navi_anim(me, 6)
                if not spawn_flam_pillar(me, s.cur_x, s.cur_y) then
                    s.stopped = true
                end
            elseif me.timer == 47 then
                h.set_navi_anim(me, 5)
            end
            if not s.stopped and me.timer > 37 and (me.timer - 37) % 18 == 0 then
                s.wave += 1
                if s.cmd_mode then
                    if s.wave == 1 then
                        for dy = -1, 1 do
                            spawn_flam_pillar(me, s.cur_x + me.facing, s.cur_y + dy)
                        end
                    elseif s.wave == 2 then
                        for dy = -2, 2 do
                            spawn_flam_pillar(me, s.cur_x + me.facing * 2, s.cur_y + dy)
                        end
                        s.stopped = true
                    end
                else
                    s.cur_x += me.facing
                    if owner then
                        if owner:dimmed_held("up") and s.cur_y > 1 then
                            s.cur_y -= 1
                        elseif owner:dimmed_held("down") and s.cur_y < 3 then
                            s.cur_y += 1
                        end
                    end
                    if not spawn_flam_pillar(me, s.cur_x, s.cur_y) then
                        s.stopped = true
                    end
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 122 then
                h.end_navi(me)
            end
        end,
        leave = h.leave_shader_alpha(5, 0),
    },
}

-- =============================================================================
-- 12. DrillMan (V1-V5, 0x106..0x10A): A6BE Actor 0x37 (0x080C4F00).
--     3 distinct phases:
--       (1) 3 staggered horizontal drills (`08-06` anim 14/5, vx=8px/f, SFX 0x12C, piercing_break)
--       (2) 3 warning-flashed vertical drills on enemy panels cracking panels (SFX 0xF3 + 0x12C)
--       (3) 3 falling boulders (`10-35`, SFX 0x95/0x101) on solid enemy panels!
-- =============================================================================
type HorizDrillState = { is_navi: boolean, last_x: number }

local DRILL_HORIZ_KIND = new.kind {
    id = "navis/drillman-horiz",
    pool = "attack",
    state = { is_navi = "bool", last_x = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: HorizDrillState
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.DRILLMAN_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = if s.is_navi then 5 else 14, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.last_x = 0
            battle.play_sound(h.DRILL_SPIN_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: HorizDrillState
            if me.panel_x ~= s.last_x and field.valid(me.panel_x, me.panel_y) then
                s.last_x = me.panel_x
                h.dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.breaking,
                    target = collision.hits_navis,
                    self_type = collision.piercing_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + 0x08_0000 * me.facing), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type VertDrillState = { ticks: number, erupted: boolean }

local DRILL_VERT_KIND = new.kind {
    id = "navis/drillman-vert",
    pool = "attack",
    state = { ticks = "u8", erupted = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = false
            local sprite = me.sprite
            sprite:load(h.DRILLMAN_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 10, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local s = me.state :: VertDrillState
            s.ticks = 0
            s.erupted = false
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: VertDrillState
            s.ticks += 1
            if not s.erupted then
                field.highlight(me.panel_x, me.panel_y)
                if s.ticks >= 22 then
                    s.erupted = true
                    me.visible = true
                    battle.play_sound(h.DRILL_ERUPT_SOUND)
                    battle.play_sound(h.DRILL_SPIN_SOUND)
                    h.dim_hitbox(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0x10_0000,
                        region = regions.single,
                        hit_effect = sparks.breaking,
                        target = collision.hits_navis,
                        self_type = collision.piercing_break,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    field.crack(me.panel_x, me.panel_y)
                    battle.effect(me.pos, h.BREAK_FX)
                end
            else
                local p = me.pos
                me.pos = Vec3.new(p.x, p.y, int.i32(p.z + 0x0A_0000))
                if me.pos.z >= 0xA0_0000 then
                    me:set_lifecycle("destroy")
                    return
                end
                me:update_sprite_while_dimmed()
            end
        else
            me:destroy()
        end
    end,
}

type BoulderState = { ticks: number }

local DRILL_BOULDER_KIND = new.kind {
    id = "navis/drillman-boulder",
    pool = "attack",
    state = { ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.DRILL_BOULDER_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0xA0_0000)
            ;(me.state :: BoulderState).ticks = 16
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: BoulderState
            field.highlight(me.panel_x, me.panel_y)
            local p = me.pos
            me.pos = Vec3.new(p.x, p.y, math.max(0, int.i32(p.z - 0x0A_0000)))
            s.ticks -= 1
            if s.ticks <= 0 then
                h.dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.heavy,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.effect(me.pos, h.IMPACT_FX)
                battle.play_sound(h.BOULDER_LAND_SOUND)
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type DrillState = { rows: { number }, horiz_idx: number, phase2: boolean, phase3: boolean }

local DRILLMAN_KIND = new.kind {
    id = "navis/drillman-controller",
    pool = "effect",
    state = { rows = "u8[3]", horiz_idx = "u8", phase2 = "bool", phase3 = "bool" },
    update = h.navi_phases {
        name = "DrillMan",
        appear = function(me: Object): boolean
            if me.phase_init == 0 then
                me.visible = false
                battle.shake_camera(1, 20)
                local back_x = if me.alliance == 0 then 1 else 6
                for row = 1, 3 do
                    local cx, cy = field.center(back_x, row)
                    h.dim_effect(Vec3.new(cx, cy, 0), h.DUST_FX)
                end
                me.timer = 0
                me.phase_init = 4
            end
            me.timer += 1
            return me.timer >= 24
        end,
        effect = function(me: Object)
            local s = me.state :: DrillState
            if me.phase_init == 0 then
                -- Materialize DrillMan (`08-06` anim 5) on back column as Phase 1 drills erupt (`Actor 0x37`).
                local back_x = if me.alliance == 0 then 1 else 6
                h.begin_navi(me, h.DRILLMAN_SPRITE, 5, false, true, true)
                h.move_navi(me, back_x, me.panel_y, 0)
                me.timer = 0
                s.horiz_idx = 0
                s.phase2 = false
                s.phase3 = false
                -- Shuffle rows {1, 2, 3}.
                local r = { 1, 2, 3 }
                for i = 3, 2, -1 do
                    local j = (battle.rng_positive() % i) + 1
                    r[i], r[j] = r[j], r[i]
                end
                s.rows[1], s.rows[2], s.rows[3] = r[1], r[2], r[3]
                me.phase_init = 4
            end
            -- Phase 1: 3 staggered horizontal drills from back column every 18f.
            if me.timer % 18 == 0 and s.horiz_idx < 3 then
                s.horiz_idx += 1
                local back_x = if me.alliance == 0 then 1 else 6
                local row = s.rows[s.horiz_idx]
                local d = battle.spawn(DRILL_HORIZ_KIND)
                if d then
                    d.panel_x, d.panel_y = back_x, row
                    d.alliance, d.flip = me.alliance, me.flip
                    d.run_while_dimmed = true
                    d:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    ;(d.state :: HorizDrillState).is_navi = s.horiz_idx == 2
                end
                if s.horiz_idx == 2 then
                    me.visible = false
                end
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
            -- Phase 2: 3 warning-flashed vertical drills cracking random enemy panels!
            if me.timer == 58 and not s.phase2 then
                s.phase2 = true
                for i = 1, 3 do
                    local tx, ty = h.random_enemy_panel(me.alliance, false)
                    if i == 1 then
                        tx, ty = h.enemy_target(me.alliance)
                    end
                    if tx and ty then
                        local v = battle.spawn(DRILL_VERT_KIND)
                        if v then
                            v.panel_x, v.panel_y = tx, ty
                            v.alliance, v.flip = me.alliance, me.flip
                            v.run_while_dimmed = true
                            v:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        end
                    end
                end
            end
            -- Phase 3: 3 falling boulders on random solid enemy panels!
            if me.timer == 96 and not s.phase3 then
                s.phase3 = true
                battle.shake_camera(2, 10)
                for _ = 1, 3 do
                    local tx, ty = h.random_enemy_panel(me.alliance, true)
                    if tx and ty then
                        local b = battle.spawn(DRILL_BOULDER_KIND)
                        if b then
                            b.panel_x, b.panel_y = tx, ty
                            b.alliance, b.flip = me.alliance, me.flip
                            b.run_while_dimmed = true
                            b:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        end
                    end
                end
            end
            me.timer += 1
            if me.timer >= 122 then
                h.abort_navi(me)
            end
        end,
    },
}

-- =============================================================================
-- 13. MetalMan (V1-V5, 0x10B..0x10F): A6BE Actor 0x1C (0x080BE2C0).
--     3t beam -> 31f interactive A+D-pad aiming across full 6x3 field -> teleports
--     to aimed panel `(tx, ty)` -> windup (anim 3, SFX 0xB4) -> smashes 1 panel
--     ahead `(tx + dir, ty)` with `collision.piercing_break`, `hit_mod = 3`,
--     breaking panel + SFX 0x7E + camera shake!
-- =============================================================================
type MetalState = { tx: number, ty: number, home_x: number, home_y: number, move_cd: number, smashed: boolean }

local METALMAN_KIND = new.kind {
    id = "navis/metalman-controller",
    pool = "effect",
    state = { tx = "u8", ty = "u8", home_x = "u8", home_y = "u8", move_cd = "u8", smashed = "bool" },
    update = h.navi_phases {
        name = "MetalMan",
        appear = h.appear_metalman(),
        effect = function(me: Object)
            local s = me.state :: MetalState
            if me.phase_init == 0 then
                h.begin_navi(me, h.METALMAN_SPRITE, 0, false, false)
                me.timer = 0
                s.home_x, s.home_y = me.panel_x, me.panel_y
                -- Default aim stands 1 panel ahead of user (smashing x+2*dir), clamped on field.
                s.tx = math.clamp(me.panel_x + me.facing, 1, 6)
                s.ty = me.panel_y
                s.move_cd = 0
                s.smashed = false
                me.phase_init = 4
            end
            if me.timer < 31 then
                -- 31f interactive A+D-pad aiming window (`0x1E` countdown)!
                local smash_x = s.tx + me.facing
                if field.valid(smash_x, s.ty) then
                    field.highlight(smash_x, s.ty)
                else
                    field.highlight(s.tx, s.ty)
                end
                local owner = battle.player(me.alliance)
                if owner and owner:dimmed_held("a") then
                    if s.move_cd > 0 then
                        s.move_cd -= 1
                    else
                        local moved = false
                        local min_x = if me.facing > 0 then 1 else 2
                        local max_x = if me.facing > 0 then 5 else 6
                        if owner:dimmed_held("right") and s.tx < max_x then
                            s.tx += 1
                            moved = true
                        elseif owner:dimmed_held("left") and s.tx > min_x then
                            s.tx -= 1
                            moved = true
                        elseif owner:dimmed_held("up") and s.ty > 1 then
                            s.ty -= 1
                            moved = true
                        elseif owner:dimmed_held("down") and s.ty < 3 then
                            s.ty += 1
                            moved = true
                        end
                        if moved then
                            s.move_cd = 6
                        end
                    end
                end
            elseif me.timer == 31 then
                h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x20_0000), h.WARP_OUT_FX)
                h.move_navi(me, s.tx, s.ty)
                h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x20_0000), h.WARP_IN_FX)
                h.set_navi_anim(me, 3)
                battle.play_sound(h.DASH_SOUND)
            elseif me.timer == 45 and not s.smashed then
                s.smashed = true
                h.set_navi_anim(me, 4)
                local sx = s.tx + me.facing
                local sy = s.ty
                if field.valid(sx, sy) then
                    h.dim_hitbox(me, {
                        panel_x = sx,
                        panel_y = sy,
                        element = 0,
                        z = 0x10_0000,
                        region = regions.single,
                        hit_effect = sparks.breaking,
                        target = collision.hits_navis,
                        self_type = collision.piercing_break,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    if field.solid(sx, sy) then
                        field.break_panel(sx, sy)
                        local cx, cy = field.center(sx, sy)
                        h.dim_effect(Vec3.new(cx, cy, 0x10_0000), h.IMPACT_FX)
                        battle.play_sound(h.CRACK_SHOT_SOUND)
                        battle.shake_camera(2, 30)
                    end
                end
            elseif me.timer == 72 then
                h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x20_0000), h.WARP_OUT_FX)
                h.move_navi(me, s.home_x, s.home_y)
                h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x20_0000), h.WARP_IN_FX)
                h.set_navi_anim(me, 0)
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 76 then
                h.end_navi(me)
            end
        end,
        leave = h.leave_beam(nil, 4),
    },
}

-- =============================================================================
-- 14. KingMan (V1-V5, 0x115..0x119): A6BE Actor 0x41 (0x080C8304) -> Atk 0x70.
--     Drops from z=140 (aborts on hole!), poses 31t, leaps fixed 3 panels ahead
--     `(x+3*dir, y)` over 38t. FIZZLES in puff if landing panel is OOB, hole, or occupied!
--     On valid landing: SFX 0x7E + center piercing_break hitbox + 4 solid-only
--     CheckMate waves (`10-3e`, SFX 0xB2, `collision.piercing`) at N/S/E/W!
-- =============================================================================
type KingState = {
    aborted: boolean,
    phase: number, -- 0=drop, 1=windup, 2=leap, 3=done
    start_x: number,
    start_y: number,
    dest_px: number,
    dest_py: number,
    elapsed: number,
}

local KINGMAN_KIND = new.kind {
    id = "navis/kingman-controller",
    pool = "effect",
    state = {
        aborted = "bool",
        phase = "u8",
        start_x = "i32",
        start_y = "i32",
        dest_px = "i8",
        dest_py = "i8",
        elapsed = "u8",
    },
    update = h.navi_phases {
        name = "KingMan",
        effect = function(me: Object)
            local s = me.state :: KingState
            if me.phase_init == 0 then
                h.begin_navi(me, h.KINGMAN_SPRITE, 0, false, true, true, 0x8C_0000)
                me.timer = 0
                s.aborted = not h.user_panel_solid(me)
                s.phase = 0
                s.dest_px = me.panel_x + me.facing * 3
                s.dest_py = me.panel_y
                s.elapsed = 0
                me.phase_init = 4
            end
            if s.phase == 0 then
                if me.timer >= 5 then
                    local nz = math.max(0, int.i32(me.pos.z - 0x18_0000))
                    me.pos = Vec3.new(me.pos.x, me.pos.y, nz)
                    if nz == 0 then
                        if s.aborted then
                            h.dim_effect(me.pos, h.PUFF_FX)
                            h.abort_navi(me)
                            return
                        end
                        s.phase = 1
                        s.elapsed = 0
                        h.set_navi_anim(me, 3)
                        battle.play_sound(h.CRACK_SHOT_SOUND)
                        battle.shake_camera(1, 10)
                    end
                end
            elseif s.phase == 1 then
                if field.valid(s.dest_px, s.dest_py) then
                    field.highlight(s.dest_px, s.dest_py)
                end
                s.elapsed += 1
                if s.elapsed >= 36 then
                    local cx, cy = field.center(me.panel_x, me.panel_y)
                    s.start_x, s.start_y = cx, cy
                    s.phase = 2
                    s.elapsed = 0
                end
            elseif s.phase == 2 then
                local dur = 38
                s.elapsed += 1
                local dx, dy = s.dest_px, s.dest_py
                if field.valid(dx, dy) then
                    field.highlight(dx, dy)
                end
                local clamped_x = math.clamp(dx, 1, 6)
                local end_x, end_y = field.center(clamped_x, dy)
                local frac = math.min(1, s.elapsed / dur)
                local px = int.i32(s.start_x + math.floor((end_x - s.start_x) * frac))
                local py = int.i32(s.start_y + math.floor((end_y - s.start_y) * frac))
                local arc_z = int.i32(math.floor(4 * frac * (1 - frac) * 0x58_0000))
                me.pos = Vec3.new(px, py, arc_z)
                if s.elapsed >= dur then
                    -- ROM 0x080C84E8: landing requires in-bounds, solid, AND unoccupied!
                    if field.valid(dx, dy) and field.check(dx, dy, h.SOLID_PANEL, h.OCCUPIED_PANEL) then
                        h.move_navi(me, dx, dy, 0)
                        battle.play_sound(h.CRACK_SHOT_SOUND)
                        battle.play_sound(h.CHECKMATE_SOUND)
                        battle.shake_camera(2, 12)
                        h.dim_hitbox(me, {
                            panel_x = dx,
                            panel_y = dy,
                            element = 0,
                            z = 0x10_0000,
                            region = regions.single,
                            hit_effect = sparks.breaking,
                            target = collision.hits_navis,
                            self_type = collision.piercing_break,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        for _, off in { { -1, 0 }, { 1, 0 }, { 0, -1 }, { 0, 1 } } do
                            local wx, wy = dx + off[1], dy + off[2]
                            if field.valid(wx, wy) and field.solid(wx, wy) then
                                h.dim_hitbox(me, {
                                    panel_x = wx,
                                    panel_y = wy,
                                    element = 0,
                                    z = 0x10_0000,
                                    region = regions.single,
                                    hit_effect = sparks.heavy,
                                    target = collision.hits_navis,
                                    self_type = collision.piercing,
                                    damage = me.damage,
                                    stamina = me.stamina,
                                    hit_mod = 3,
                                })
                                local cx, cy = field.center(wx, wy)
                                h.dim_effect(Vec3.new(cx, cy, 0x08_0000), h.KINGMAN_WAVE_FX)
                            end
                        end
                        s.phase = 3
                        s.elapsed = 0
                    else
                        -- Fizzles in puff!
                        h.dim_effect(Vec3.new(px, py, 0x10_0000), h.PUFF_FX)
                        h.abort_navi(me)
                        return
                    end
                end
            else
                s.elapsed += 1
                if s.elapsed >= 31 then
                    h.end_navi(me)
                    return
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 140 then
                h.end_navi(me)
            end
        end,
        leave = h.leave_alpha(32, 0),
    },
}

-- =============================================================================
-- 15. DarkMan (V1-V5, 0x124..0x128): A6BE Actor 0x5B (0x080D1D44).
--     Aborts on user hole; spawns live-battle bat swarm (`16/18/20/22/24`
--     destructible 1-HP downward-flying bats `08-0f` anim 6, every 12f, NO
--     status effects!) AND spawns a 1-HP DarkHole (`10-42`) at `(x+dir, y)`!
-- =============================================================================
type DarkBatState = { y_px: number }

local DARK_BAT_KIND = new.kind {
    id = "navis/darkman-bat",
    pool = "attack",
    state = { y_px = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, 1) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.DARKMAN_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 6, 0xFF
            me.panel_y = 1
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            me.hp, me.max_hp = 1, 1
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.piercing, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.charged)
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
            local p = me.pos
            -- Fly vertically downward across rows 1 -> 3 (vy = +1.6 px/f ≈ 0x01_9999).
            me.pos = Vec3.new(p.x, int.i32(p.y + 0x01_9999), p.z)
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

type DarkSwarmState = { remaining: number, tick: number }

local DARK_SWARM_KIND = new.kind {
    id = "navis/darkman-swarm",
    pool = "attack",
    state = { remaining = "u8", tick = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            ;(me.state :: DarkSwarmState).tick = 0
            battle.play_sound(h.FADE_SOUND)
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: DarkSwarmState
            if s.tick % 12 == 0 and s.remaining > 0 then
                s.remaining -= 1
                local opp_side = bit32.bxor(me.alliance, 1)
                local cols: { number } = {}
                for x = 1, 6 do
                    for y = 1, 3 do
                        local p = field.panel(x, y)
                        if p and p.alliance == opp_side then
                            table.insert(cols, x)
                            break
                        end
                    end
                end
                if #cols > 0 then
                    local col = cols[(battle.rng_positive() % #cols) + 1]
                    local bat = battle.spawn(DARK_BAT_KIND)
                    if bat then
                        bat.panel_x, bat.panel_y = col, 1
                        bat.alliance, bat.flip = me.alliance, me.flip
                        bat:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    end
                end
                if s.tick % 36 == 0 then
                    battle.play_sound(h.DARK_BAT_SOUND)
                end
            end
            s.tick += 1
            if s.remaining == 0 then
                me:set_lifecycle("destroy")
            end
        else
            me:destroy()
        end
    end,
}

-- 1-HP DarkHole spawned by DarkMan on fade-out (`10-42`, opens after 300t for 100t -> `api.set_dark_hole`).
type NaviDarkHoleState = { phase: number, ticks: number }

local function navi_darkhole_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    battle.effect(me.pos, h.PUFF_FX)
    me.visible = false
    me:set_lifecycle("destroy")
end

local NAVI_DARKHOLE_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, h.SOLID_PANEL, h.OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = navi_darkhole_destroy,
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
        local s = me.state :: NaviDarkHoleState
        s.ticks -= 1
        if s.phase == 0 and s.ticks <= 0 then
            s.phase = 1
            s.ticks = 100
            me.anim, me.anim_loaded = 1, 0xFF
            api.set_dark_hole(me.alliance, 100)
            battle.play_sound(h.DARK_HOLE_SOUND)
        elseif s.phase == 1 and s.ticks <= 0 then
            me.anim, me.anim_loaded = 2, 0xFF
            me:set_action(2)
        end
    end,
}

local NAVI_DARKHOLE_KIND = new.kind {
    id = "navis/darkman-hole",
    pool = "attack",
    state = { phase = "u8", ticks = "u16" },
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
            sprite:load(h.DARKHOLE_SPRITE)
            sprite.shadow = "hidden"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 1, 1
            me.timer = 600
            local s = me.state :: NaviDarkHoleState
            s.phase = 0
            s.ticks = 300
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            battle.play_sound(h.FADE_SOUND)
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
                local fn = NAVI_DARKHOLE_ACTIONS[a]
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

type DarkCtrlState = { count: number, aborted: boolean, spawned: boolean }

local DARKMAN_KIND = new.kind {
    id = "navis/darkman-controller",
    pool = "effect",
    state = { count = "u8", aborted = "bool", spawned = "bool" },
    update = h.navi_phases {
        name = "DarkMan",
        appear = h.appear_alpha(h.DARKMAN_SPRITE, false),
        effect = function(me: Object)
            local s = me.state :: DarkCtrlState
            if me.phase_init == 0 then
                me.timer = 0
                s.aborted = not h.user_panel_solid(me)
                s.spawned = false
                if s.aborted then
                    h.end_navi(me)
                    return
                end
                me.phase_init = 4
            end
            if me.timer == 20 then
                h.set_navi_anim(me, 3)
            elseif me.timer == 61 and not s.spawned then
                s.spawned = true
                local sw = battle.spawn(DARK_SWARM_KIND)
                if sw then
                    sw.panel_x, sw.panel_y = me.panel_x, me.panel_y
                    sw.alliance, sw.flip = me.alliance, me.flip
                    sw:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    ;(sw.state :: DarkSwarmState).remaining = s.count
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 82 then
                h.end_navi(me)
            end
        end,
        -- ROM 0x080E39AE: DarkHole spawns 1 panel ahead on alpha fade-out even if DarkMan aborted on a hole!
        leave = h.leave_alpha(31, 0, function(me: Object)
            local hx = me.panel_x + me.facing
            if field.valid(hx, me.panel_y) and field.check(hx, me.panel_y, h.SOLID_PANEL, h.OCCUPIED_PANEL) then
                local dh = battle.spawn(NAVI_DARKHOLE_KIND)
                if dh then
                    dh.panel_x, dh.panel_y = hx, me.panel_y
                    dh.alliance, dh.flip = me.alliance, me.flip
                    dh.run_while_dimmed = true
                    obstacle.register(dh, me.alliance, 1)
                end
            end
        end),
    },
}

local function darkman_hook(bats: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(DARKMAN_KIND, user, spec, true)
        if o then
            (o.state :: DarkCtrlState).count = bats
        end
        return o
    end
end

-- =============================================================================
-- 16. JapanMan (V1-V5, 0x129..0x12D): A6BE Actor 0x61 (0x080D391C).
--     Stays on USER's panel (aborts if hole!), alternating A/B mashing extends
--     flurry from 3 to 6 hits (`regions.wide` at `(x+2*dir, y)`, `hit_mod=1`,
--     `collision.thrown_piercing` — NOT sword!, SFX 0x132) + 3-tile forward
--     finisher (`x+1..3*dir`, `hit_mod=3`, SFX 0x131)!
-- =============================================================================
type JapanState = {
    aborted: boolean,
    stage: number, -- 0=wait, 1=flurry, 2=pause, 3=finisher, 4=done
    ticks: number,
    flurry_left: number,
    mash_count: number,
    expect_b: boolean,
    fin_step: number,
}

local JAPANMAN_KIND = new.kind {
    id = "navis/japanman-controller",
    pool = "effect",
    state = {
        aborted = "bool",
        stage = "u8",
        ticks = "u8",
        flurry_left = "u8",
        mash_count = "u8",
        expect_b = "bool",
        fin_step = "u8",
    },
    update = h.navi_phases {
        name = "JapanMan",
        appear = h.appear_alpha(h.JAPANMAN_SPRITE, false),
        effect = function(me: Object)
            local s = me.state :: JapanState
            if me.phase_init == 0 then
                me.timer = 0
                s.aborted = not h.user_panel_solid(me)
                if s.aborted then
                    h.end_navi(me)
                    return
                end
                s.stage = 0
                s.ticks = 0
                s.flurry_left = 3
                s.mash_count = 0
                s.expect_b = false
                s.fin_step = 0
                me.phase_init = 4
            end
            if s.stage == 0 then
                s.ticks += 1
                if s.ticks >= 31 then
                    s.stage = 1
                    s.ticks = 0
                    h.set_navi_anim(me, 6)
                end
            elseif s.stage == 1 then
                -- Poll alternating A / B mashing to earn up to +3 extra flurry thrusts (3 -> 6)!
                local owner = battle.player(me.alliance)
                if owner then
                    if not s.expect_b and owner:dimmed_pressed("a") then
                        s.expect_b = true
                        s.mash_count += 1
                    elseif s.expect_b and owner:dimmed_pressed("b") then
                        s.expect_b = false
                        s.mash_count += 1
                    end
                end
                if s.ticks % 12 == 0 and s.flurry_left > 0 then
                    s.flurry_left -= 1
                    local fx = me.panel_x + me.facing * 2
                    if field.valid(fx, me.panel_y) then
                        h.dim_hitbox(me, {
                            panel_x = fx,
                            panel_y = me.panel_y,
                            element = 0,
                            z = 0x16_0000,
                            region = regions.wide,
                            hit_effect = sparks.heavy,
                            target = collision.hits_navis,
                            self_type = collision.thrown_piercing,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 1,
                        })
                        battle.region_effects(fx, me.panel_y, regions.wide, me.alliance, h.FLASH_FX, 0x10_0000)
                        battle.play_sound(h.SPEAR_FLURRY_SOUND)
                    end
                    if s.flurry_left == 0 then
                        -- Award extra flurry thrusts from A/B mash count (6-7 -> +1, 8-10 -> +2, >=11 -> +3).
                        local bonus = if s.mash_count >= 11 then 3 elseif s.mash_count >= 8 then 2 elseif s.mash_count >= 6 then 1 else 0
                        if bonus > 0 and s.ticks < 72 then
                            s.flurry_left = bonus
                            s.mash_count = 0
                        end
                    end
                end
                s.ticks += 1
                if s.flurry_left == 0 and s.ticks % 12 == 11 then
                    s.stage = 2
                    s.ticks = 0
                    h.set_navi_anim(me, 0)
                end
            elseif s.stage == 2 then
                s.ticks += 1
                if s.ticks >= 20 then
                    s.stage = 3
                    s.ticks = 0
                    s.fin_step = 0
                    h.set_navi_anim(me, 5)
                    battle.play_sound(h.SPEAR_FINISH_SOUND)
                end
            elseif s.stage == 3 then
                if s.ticks % 4 == 0 and s.fin_step < 3 then
                    s.fin_step += 1
                    local fx = me.panel_x + me.facing * s.fin_step
                    if field.valid(fx, me.panel_y) then
                        h.dim_hitbox(me, {
                            panel_x = fx,
                            panel_y = me.panel_y,
                            element = 0,
                            z = 0x16_0000,
                            region = regions.single,
                            hit_effect = sparks.heavy,
                            target = collision.hits_navis,
                            self_type = collision.thrown_piercing,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        local cx, cy = field.center(fx, me.panel_y)
                        h.dim_effect(Vec3.new(cx, cy, 0x10_0000), h.IMPACT_FX)
                    end
                end
                s.ticks += 1
                if s.ticks >= 30 then
                    h.end_navi(me)
                    return
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 190 then
                h.end_navi(me)
            end
        end,
        leave = h.leave_alpha(31, 0),
    },
}

-- =============================================================================
-- 17. Punk (0x110): A6BE Actor 0x45 (0x080C9B78).
--     Aborts on hole! Polls command inputs during 24f windup (`bonus = dmg - 180`):
--       1. B + Back: Giant Ball (`10-40`, `400 + b`, hit_mod=0, confuse, SFX 0xBD)
--       2. Down + Forward: Dual Rollers (`10-43`, `100 + b` rows 1 & 3) + 2x Wide Slash (`200 + b`, SFX 0x7F)
--       3. HP <= 25% MaxHP: Sine-Wave Roll (`360 + b`, piercing_break, SFX 0x133, stops on hole)
--       4. Default: Perimeter Loop Roll (`180 + b`, piercing_break, SFX 0x133, stops on hole)
-- =============================================================================
type PunkProjState = { giant: boolean, tick: number }

local PUNK_BALL_KIND = new.kind {
    id = "navis/punk-ball",
    pool = "attack",
    state = { giant = "bool", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: PunkProjState
            me.visible = true
            local sprite = me.sprite
            sprite:load(if s.giant then h.PUNK_BIG_BALL_SPRITE else h.PUNK_ROLLER_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.tick = 0
            battle.play_sound(if s.giant then h.CLAW_SOUND else h.PUNK_ROLL_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: PunkProjState
            if s.tick == 0 then
                h.dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.breaking,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = if s.giant then 0 else 3,
                    status = if s.giant then statuses.confuse else nil,
                })
            end
            s.tick += 1
            if s.tick >= 4 then
                s.tick = 0
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) then
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type PunkState = {
    aborted: boolean,
    move_id: number, -- 1=perimeter(180), 2=sine(360), 3=giantball(400), 4=slash+rollers(200/100)
    bonus: number,
    step: number,
    target_col: number,
}

local function poll_punk_cmd(me: Object, t: number)
    local s = me.state :: PunkState
    if t == 0 then
        s.move_id = 0
    end
    local owner = battle.player(me.alliance)
    if owner and s.move_id == 0 then
        local back_key: Key = if me.alliance == 0 then "left" else "right"
        local fwd_key: Key = if me.alliance == 0 then "right" else "left"
        if owner:dimmed_held("b") and owner:dimmed_held(back_key) then
            s.move_id = 3 -- Giant Ball (400 + bonus)
        elseif owner:dimmed_held("down") and owner:dimmed_held(fwd_key) then
            s.move_id = 4 -- Dual Rollers + 2x Wide Slash
        end
    end
end

local punk_leave_alpha = h.leave_alpha(20, 0)
local punk_leave_beam = h.leave_beam(7, 10)

local PUNK_KIND = new.kind {
    id = "navis/punk-controller",
    pool = "effect",
    state = { aborted = "bool", move_id = "u8", bonus = "u16", step = "u8", target_col = "u8" },
    update = h.navi_phases {
        name = "Punk",
        appear = h.appear_alpha(h.PUNK_SPRITE, false, poll_punk_cmd),
        effect = function(me: Object)
            local s = me.state :: PunkState
            if me.phase_init == 0 then
                me.timer = 0
                s.aborted = not h.user_panel_solid(me)
                if s.aborted then
                    h.end_navi(me)
                    return
                end
                s.bonus = if me.damage >= 180 then (me.damage - 180) else 0
                s.step = 0
                s.target_col = h.enemy_front_col(me.alliance)
                h.set_navi_anim(me, 6)
                me.phase_init = 4
            end
            if me.timer < 10 then
                -- Continue polling command inputs during 10t windup (`0x080CA4A0`).
                poll_punk_cmd(me, 1)
            elseif me.timer == 10 then
                if s.move_id == 0 then
                    local owner = battle.player(me.alliance)
                    if owner and owner.max_hp > 0 and owner.hp <= math.floor(owner.max_hp / 4) then
                        s.move_id = 2 -- Sine-Wave Roll (360 + bonus)
                    else
                        s.move_id = 1 -- Default Perimeter Loop Roll (180 + bonus)
                    end
                end
                if s.move_id == 3 then
                    h.set_navi_anim(me, 3)
                    local bx = me.panel_x + me.facing
                    if field.valid(bx, me.panel_y) then
                        local b = battle.spawn(PUNK_BALL_KIND)
                        if b then
                            b.panel_x, b.panel_y = bx, me.panel_y
                            b.alliance, b.flip = me.alliance, me.flip
                            b.run_while_dimmed = true
                            b:set_damage_word(400 + s.bonus)
                            ;(b.state :: PunkProjState).giant = true
                        end
                    end
                elseif s.move_id == 4 then
                    -- Spawn Dual Rollers on rows 1 & 3 + warp for 2x Wide Slash!
                    local bx = me.panel_x + me.facing
                    for _, r in { 1, 3 } do
                        if field.valid(bx, r) then
                            local b = battle.spawn(PUNK_BALL_KIND)
                            if b then
                                b.panel_x, b.panel_y = bx, r
                                b.alliance, b.flip = me.alliance, me.flip
                                b.run_while_dimmed = true
                                b:set_damage_word(100 + s.bonus)
                                ;(b.state :: PunkProjState).giant = false
                            end
                        end
                    end
                    local stand_x = s.target_col - me.facing
                    if field.valid(stand_x, 2) then
                        h.move_navi(me, stand_x, 2)
                    end
                    h.set_navi_anim(me, 4)
                else
                    h.set_navi_anim(me, 6)
                    battle.play_sound(h.PUNK_ROLL_SOUND)
                end
            else
                if s.move_id == 3 then
                    if me.timer >= 44 then
                        h.end_navi(me)
                        return
                    end
                elseif s.move_id == 4 then
                    if me.timer == 16 or me.timer == 24 then
                        h.set_navi_anim(me, 5)
                        h.dim_hitbox(me, {
                            panel_x = s.target_col,
                            panel_y = 2,
                            element = 0,
                            z = 0x10_0000,
                            region = regions.wide,
                            hit_effect = sparks.heavy,
                            target = collision.hits_navis,
                            self_type = collision.piercing,
                            damage = 200 + s.bonus,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        battle.region_effects(s.target_col, 2, regions.wide, me.alliance, h.SLASH_FX, 0x10_0000)
                        battle.play_sound(h.MIST_STRIKE_SOUND)
                    elseif me.timer >= 38 then
                        h.end_navi(me)
                        return
                    end
                else
                    -- Move 1 (Perimeter Loop, 180+b) or Move 2 (Sine-Wave Roll, 360+b)
                    if me.timer == 16 then
                        h.set_navi_anim(me, 7)
                    end
                    if me.timer >= 16 and (me.timer - 16) % 4 == 0 then
                        local dmg = if s.move_id == 2 then (360 + s.bonus) else (180 + s.bonus)
                        local nx: number, ny: number
                        if s.move_id == 2 then
                            -- Sine wave sweeping cols 1..6 oscillating y = 2, 1, 2, 3, 2, 1
                            local sine_rows: { number } = { 2, 1, 2, 3, 2, 1 }
                            s.step += 1
                            if s.step > 6 then
                                h.end_navi(me)
                                return
                            end
                            nx = if me.alliance == 0 then s.step else (7 - s.step)
                            ny = sine_rows[s.step]
                        else
                            -- Perimeter loop across front enemy col & opponent rows
                            s.step += 1
                            local path_x: { number } = {
                                s.target_col,
                                s.target_col,
                                s.target_col,
                                math.clamp(s.target_col + me.facing, 1, 6),
                                math.clamp(s.target_col + me.facing, 1, 6),
                                math.clamp(s.target_col + me.facing, 1, 6),
                            }
                            local path_y: { number } = { 1, 2, 3, 3, 2, 1 }
                            if s.step > 6 then
                                h.end_navi(me)
                                return
                            end
                            nx, ny = path_x[s.step], path_y[s.step]
                        end
                        if not field.valid(nx, ny) or not field.solid(nx, ny) then
                            h.dim_effect(me.pos, h.PUFF_FX)
                            h.end_navi(me)
                            return
                        end
                        h.move_navi(me, nx, ny)
                        h.dim_hitbox(me, {
                            panel_x = nx,
                            panel_y = ny,
                            element = 0,
                            z = 0x10_0000,
                            region = regions.single,
                            hit_effect = sparks.breaking,
                            target = collision.hits_navis,
                            self_type = collision.piercing_break,
                            damage = dmg,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        h.dim_effect(me.pos, h.BURST_FX)
                    end
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 70 then
                h.end_navi(me)
            end
        end,
        leave = function(me: Object): boolean
            local s = me.state :: PunkState
            if s.aborted or s.move_id == 3 then
                return punk_leave_alpha(me)
            end
            return punk_leave_beam(me)
        end,
    },
}

local desrtman_hook = h.simple_hook(DESRTMAN_KIND)
local flamman_hook = h.simple_hook(FLAMMAN_KIND)
local drillman_hook = h.simple_hook(DRILLMAN_KIND)
local metalman_hook = h.simple_hook(METALMAN_KIND)
local kingman_hook = h.simple_hook(KINGMAN_KIND)
local japanman_hook = h.simple_hook(JAPANMAN_KIND)
local punk_hook = h.simple_hook(PUNK_KIND)

return {
    -- DesrtMan V1-V5 (0x0F7..0x0FB)
    desrtman = h.navi_chip({ "D" }, "null", "null", 120, 38, 2, desrtman_hook),
    desrtmnv2 = h.navi_chip({ "D" }, "null", "null", 140, 52, 3, desrtman_hook),
    desrtmnv3 = h.navi_chip({ "D" }, "null", "null", 160, 64, 4, desrtman_hook),
    desrtmnv4 = h.navi_chip({ "D" }, "null", "null", 180, 72, 4, desrtman_hook),
    desrtmnv5 = h.navi_chip({ "D" }, "null", "null", 210, 80, 4, desrtman_hook, "giga"),
    -- FlamMan V1-V5 (0x101..0x105)
    flamman = h.navi_chip({ "F" }, "fire", "fire", 120, 32, 2, flamman_hook),
    flammanv2 = h.navi_chip({ "F" }, "fire", "fire", 150, 52, 3, flamman_hook),
    flammanv3 = h.navi_chip({ "F" }, "fire", "fire", 180, 62, 4, flamman_hook),
    flammanv4 = h.navi_chip({ "F" }, "fire", "fire", 210, 72, 4, flamman_hook),
    flammanv5 = h.navi_chip({ "F" }, "fire", "fire", 240, 82, 4, flamman_hook, "giga"),
    -- DrillMan V1-V5 (0x106..0x10A)
    drillman = h.navi_chip({ "D" }, "null", "break", 70, 66, 2, drillman_hook),
    drillmnv2 = h.navi_chip({ "D" }, "null", "break", 90, 70, 3, drillman_hook),
    drillmnv3 = h.navi_chip({ "D" }, "null", "break", 110, 74, 4, drillman_hook),
    drillmnv4 = h.navi_chip({ "D" }, "null", "break", 130, 78, 4, drillman_hook),
    drillmnv5 = h.navi_chip({ "D" }, "null", "break", 150, 82, 4, drillman_hook, "giga"),
    -- MetalMan V1-V5 (0x10B..0x10F)
    metalman = h.navi_chip({ "M" }, "null", "break", 100, 40, 2, metalman_hook),
    metalmnv2 = h.navi_chip({ "M" }, "null", "break", 130, 60, 3, metalman_hook),
    metalmnv3 = h.navi_chip({ "M" }, "null", "break", 160, 70, 4, metalman_hook),
    metalmnv4 = h.navi_chip({ "M" }, "null", "break", 190, 80, 4, metalman_hook),
    metalmnv5 = h.navi_chip({ "M" }, "null", "break", 250, 90, 4, metalman_hook, "giga"),
    -- Punk (0x110)
    punk = h.navi_chip({ "P" }, "null", "break", 180, 92, 4, punk_hook),
    -- KingMan V1-V5 (0x115..0x119)
    kingman = h.navi_chip({ "K" }, "null", "break", 140, 36, 2, kingman_hook),
    kingmanv2 = h.navi_chip({ "K" }, "null", "break", 170, 48, 3, kingman_hook),
    kingmanv3 = h.navi_chip({ "K" }, "null", "break", 200, 60, 4, kingman_hook),
    kingmanv4 = h.navi_chip({ "K" }, "null", "break", 240, 72, 4, kingman_hook),
    kingmanv5 = h.navi_chip({ "K" }, "null", "break", 280, 84, 4, kingman_hook, "giga"),
    -- DarkMan V1-V5 (0x124..0x128; ROM 0x080D1EB4 -> 16/18/20/22/24 bats!)
    darkman = h.navi_chip({ "D" }, "null", "null", 30, 72, 2, darkman_hook(16)),
    darkmanv2 = h.navi_chip({ "D" }, "null", "null", 30, 76, 3, darkman_hook(18)),
    darkmanv3 = h.navi_chip({ "D" }, "null", "null", 30, 80, 4, darkman_hook(20)),
    darkmanv4 = h.navi_chip({ "D" }, "null", "null", 30, 84, 4, darkman_hook(22)),
    darkmanv5 = h.navi_chip({ "D" }, "null", "null", 30, 88, 4, darkman_hook(24), "giga"),
    -- JapanMan V1-V5 (0x129..0x12D; 3-6 A/B mash flurry + 1 finisher across all tiers!)
    japanman = h.navi_chip({ "Y" }, "null", "null", 40, 82, 2, japanman_hook),
    japanmnv2 = h.navi_chip({ "Y" }, "null", "null", 45, 85, 3, japanman_hook),
    japanmnv3 = h.navi_chip({ "Y" }, "null", "null", 50, 88, 4, japanman_hook),
    japanmnv4 = h.navi_chip({ "Y" }, "null", "null", 55, 91, 4, japanman_hook),
    japanmnv5 = h.navi_chip({ "Y" }, "null", "null", 60, 94, 4, japanman_hook, "giga"),
}
