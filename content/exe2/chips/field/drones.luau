--!strict

local collision = require("../../rules/collision")
local crack = require("../../lib/crack")
local hitbox = require("../../lib/hitbox")
local poltrgst = require("../../lib/poltrgst")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")
local panels = require("@exelib/panels")
local SATELLITE_SPRITE = asset.sprite("satellite") -- `"04-19"`
local REMOBIT_SPRITE = asset.sprite("remobit") -- `"04-13"`
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 29 }
local WARP_APPEAR_FX = new.effect { sprite = asset.sprite("navi-warp-beam"), anim = 1, palette = 0, steps = 4 }
local WARP_DEPART_FX = new.effect { sprite = asset.sprite("navi-warp-beam"), anim = 2, palette = 0, steps = 4 }
-- AE2E `Eff00[0x3D]` (`0x080BA1CC + 0x3D*4`, `r4 = 0x0010003D`): `"04-13"` `anim 2`, `16`f.
local REMOBIT_BOLT_FX = new.effect { sprite = REMOBIT_SPRITE, anim = 2, palette = 0, steps = 16 }
local BLAST_SOUND = asset.sound("hit-bomb") -- SFX `0x76`
local CRACK_SOUND = asset.sound("panel-crack") -- SFX `0x7B`
local PRISM_LAND_SOUND = asset.sound("prism-land") -- SFX `0x7E`
local LIGHTNING_SOUND = asset.sound("lightning") -- SFX `0xBB`

-- =============================================================================
-- 6. Real-Time Class-1 Summons:
--    - `Satelit1..3` (`Atk33` `0x080ABDE0`, `"04-19"` pal `0/2/4`, `50/80/120` HP, sine-wave + obstacle orbit)
--    - `Remobit1..3` (`Atk6D` `0x080B4220` `40/10/100`-HP controller box + `Atk6C` `0x080B3C88` patrolling drone)
--    - `LilCloud/MedCloud/BigCloud` (`Atk52` `0x080AF658`, `"10-02"`, `300`f Aqua rain cloud)
--    - `Meteor9..18` (`Atk30` `0x080AB530`, `"0c-26"` `40/60/80/100`-HP rod dropping `9/12/15/18` meteors)
-- =============================================================================
-- AE2E `0x0808C9A8` (`16`B/tier): horizontal speed, sine angular step, orbit angular step.
local SATELIT_VX: { [number]: number } = { [1] = 0x01_8000, [2] = 0x02_3333, [3] = 0x03_0000 }
local SATELIT_WAVE_STEP: { [number]: number } = { [1] = -0x04D487, [2] = -0x071C71, [3] = -0x09D89D }
local SATELIT_ORBIT_STEP: { [number]: number } = { [1] = 0x01B4E8, [2] = 0x0253C8, [3] = 0x033333 }
-- AE2E `0x08004A6C` quarter-wave Q8 `sin` table (`0..64` -> `0..256`, deterministic integer trig).
local GBA_SIN_Q: { number } = {
    0, 6, 12, 18, 25, 31, 37, 43, 49, 56, 62, 68, 74, 80, 86, 92,
    97, 103, 109, 115, 120, 126, 131, 136, 142, 147, 152, 157, 162, 167, 171, 176,
    181, 185, 189, 193, 197, 201, 205, 209, 212, 216, 219, 222, 225, 228, 231, 234,
    236, 238, 241, 243, 244, 246, 248, 249, 251, 252, 253, 254, 254, 255, 255, 255, 256,
}

local function gba_sin(idx: number): number
    local a = bit32.band(idx, 255)
    if a <= 64 then
        return GBA_SIN_Q[a + 1]
    elseif a <= 128 then
        return GBA_SIN_Q[128 - a + 1]
    elseif a <= 192 then
        return -GBA_SIN_Q[a - 128 + 1]
    else
        return -GBA_SIN_Q[256 - a + 1]
    end
end

local function gba_cos(idx: number): number
    return gba_sin(idx + 64)
end

local function satelit_orbit_pos(cx: number, cy: number, angle: number): (number, number)
    local idx = bit32.rshift(bit32.band(angle, 0x00FFFFFF), 16)
    -- AE2E `0x08000DE4` / `0x080AC072..0x080AC086`: clockwise orbit (`+sin` in screen +Y down).
    local ox = int.i32(math.floor((gba_cos(idx) * 24 * 0x1AA) / 256) * 256)
    local oy = int.i32(gba_sin(idx) * 24 * 256)
    return int.i32(cx + ox), int.i32(cy + oy)
end

local function gba_orbit_angle(dx: number, dy: number): number
    local best_a, best_dot = 0, -0x7FFFFFFF
    local px, py = dx // 0x10000, dy // 0x10000
    for a = 0, 255 do
        local dot = gba_cos(a) * px + gba_sin(a) * py
        if dot > best_dot then
            best_dot = dot
            best_a = a
        end
    end
    return bit32.lshift(best_a, 16)
end

type SatelitObjState = {
    tier: number,
    mode: number, -- 0=init-flight, 1=sine-wave, 2=orbit-slide(8f), 3=orbit-loop(300f)
    slide_ticks: number,
    angle: number,
    vx: number,
    vy: number,
    cx: number,
    cy: number,
}

local function satelit_try_orbit(me: Object, s: SatelitObjState, c: Collision, old_px: number, old_py: number, cur_px: number, cur_py: number): boolean
    if field.valid(cur_px, cur_py) and bit32.btest(field.flags(cur_px, cur_py), 0x0080_0000) then
        local ocx, ocy = field.center(cur_px, cur_py)
        local px0, py0 = field.center(old_px, old_py)
        s.cx, s.cy = ocx, ocy
        s.angle = gba_orbit_angle(px0 - ocx, py0 - ocy)
        local tx, ty = satelit_orbit_pos(ocx, ocy, s.angle)
        s.vx = int.i32((tx - me.pos.x) // 8)
        s.vy = int.i32((ty - me.pos.y) // 8)
        s.slide_ticks = 8
        me.timer = 300
        me.panel_x, me.panel_y = old_px, old_py
        c.panel_x, c.panel_y = old_px, old_py
        s.mode = 2
        return true
    end
    c.panel_x, c.panel_y = cur_px, cur_py
    return false
end

local SATELIT_OBJ = new.kind {
    id = "field/satellite-orbiter",
    pool = "attack",
    state = {
        tier = "u8",
        mode = "u8",
        slide_ticks = "u8",
        angle = "u32",
        vx = "i32",
        vy = "i32",
        cx = "i32",
        cy = "i32",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: SatelitObjState
            local tier = math.clamp(s.tier, 1, 3)
            me.visible = true
            local sp = me.sprite
            sp:load(SATELLITE_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            sp.palette = (tier - 1) * 2
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            -- AE2E `0x080ABE3E`: `z = 0` (`SpriteNoShadow`), spawn `Eff00[0x15]` appear flash at `z + 32`!
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local hp = if tier == 1 then 50 elseif tier == 2 then 80 else 120
            me.hp, me.max_hp = hp, hp
            me.timer = 300
            s.mode = 0
            s.slide_ticks = 0
            s.angle = 0
            s.vx = 0
            s.vy = 0
            s.cx, s.cy = 0, 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            -- AE2E `Atk33`: immune to own-side attacks (`hit_by_other_side`), NOT dim-active (`self=0x19` lacks `0x00010000`).
            me:setup_collision(collision.attack_object, collision.hit_by_other_side, 3)
            me.collision:set_hit_effect(sparks.elec)
            me.collision:set_region(regions.single)
            if not battle.dimmed() then
                me.collision:present()
            end
            local fx = battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x20_0000), WARP_APPEAR_FX)
            if fx then
                fx.run_while_dimmed = true
            end
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            local raw_flags = c.hit_flags
            if raw_flags ~= 0 then
                -- AE2E `0x080ABEAC`: hitting a target disables collision until panel transition (no self-destruct!).
                c:set_region(nil)
            end
            if bit32.btest(raw_flags, 0x02) then
                -- Saito Break bit `0x02` instant-kills Satelit with `SFX 0x76` + `BLAST_FX`!
                me.hp = 0
            elseif me:take_damage(0) < 0 then
                me.hp = 0
            end
            me:hit_spark()
            if battle.over() or me.hp <= 0 then
                c:set_region(nil)
                obstacle.unregister(me)
                if me.hp <= 0 then
                    battle.play_sound(BLAST_SOUND)
                    local fx = battle.effect(me.pos, BLAST_FX)
                    if fx and battle.dimmed() then
                        fx.run_while_dimmed = true
                    end
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                -- Do NOT present collision during dimming (`self=0x19` lacks dim-active bit `0x00010000`).
                return
            end
            local s = me.state :: SatelitObjState
            local tier = math.clamp(s.tier, 1, 3)
            if s.mode == 0 then
                -- AE2E `0x080ABF2C`: pick initial sine half-phase (`0` or `0x80_0000`), forward `vx`, `SFX 0xBB`.
                s.angle = if bit32.btest(battle.rng(), 0x80000000) then 0x00800000 else 0
                s.vx = me.facing * (SATELIT_VX[tier] or 0x01_8000)
                battle.play_sound(LIGHTNING_SOUND)
                s.mode = 1
            elseif s.mode == 1 then
                -- AE2E `0x080ABF52`: sine wave `y = 28 + (sin(angle >> 16) * 24 << 16) >> 8`, linear `x += vx`, leave at `|x| > 152` px.
                s.angle = bit32.band(s.angle + (SATELIT_WAVE_STEP[tier] or -0x04D487), 0x00FFFFFF)
                local ny = int.i32(0x1C_0000 + gba_sin(bit32.rshift(s.angle, 16)) * 24 * 256)
                local nx = int.i32(me.pos.x + s.vx)
                me.pos = Vec3.new(nx, ny, 0)
                if math.abs(nx) > 0x98_0000 then
                    c:set_region(nil)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                local old_px, old_py = me.panel_x, me.panel_y
                me:set_panel_from_coordinates()
                local cur_px, cur_py = me.panel_x, me.panel_y
                if cur_px ~= old_px or cur_py ~= old_py then
                    c:set_region(regions.single)
                    -- AE2E `0x0808CE04`: neutral obstacle (`0x0080_0000` in Saito) triggers 300f orbit!
                    satelit_try_orbit(me, s, c, old_px, old_py, cur_px, cur_py)
                end
                if field.valid(me.panel_x, me.panel_y) then
                    field.highlight(me.panel_x, me.panel_y)
                end
            elseif s.mode == 2 then
                -- AE2E `0x080AC034`: 8f linear slide onto elliptical orbit ring around obstacle.
                if field.valid(me.panel_x, me.panel_y) then
                    field.highlight(me.panel_x, me.panel_y)
                end
                me.pos = Vec3.new(int.i32(me.pos.x + s.vx), int.i32(me.pos.y + s.vy), 0)
                s.slide_ticks -= 1
                if s.slide_ticks == 0 then
                    s.mode = 3
                end
            else
                -- AE2E `0x080AC05C`: 300f elliptical orbit around obstacle, chaining onto a 2nd neutral obstacle if encountered!
                s.angle = bit32.band(s.angle + (SATELIT_ORBIT_STEP[tier] or 0x01B4E8), 0x00FFFFFF)
                local ox, oy = satelit_orbit_pos(s.cx, s.cy, s.angle)
                me.pos = Vec3.new(ox, oy, 0)
                local old_px, old_py = me.panel_x, me.panel_y
                me:set_panel_from_coordinates()
                local cur_px, cur_py = me.panel_x, me.panel_y
                local chained = false
                if cur_px ~= old_px or cur_py ~= old_py then
                    c:set_region(regions.single)
                    chained = satelit_try_orbit(me, s, c, old_px, old_py, cur_px, cur_py)
                end
                if not chained then
                    me.timer -= 1
                    if me.timer <= 0 then
                        c:set_region(nil)
                        obstacle.unregister(me)
                        battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x20_0000), WARP_DEPART_FX)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                end
                if field.valid(me.panel_x, me.panel_y) then
                    field.highlight(me.panel_x, me.panel_y)
                end
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type RemobitDroneState = {
    tier: number,
    phase: number,
    step_idx: number,
    vert_dir: number,
    horiz_dir: number,
    axis: number,
    timer: number,
    target_coord: number,
    vel: number,
}

local REMOBIT_SPEEDS: { [number]: number } = {
    [1] = 0x4CCC, -- AE2E `0x080B4208`: 0.3 px/f
    [2] = 0x6666, -- 0.4 px/f
    [3] = 0x3333, -- 0.2 px/f
}

-- AE2E `0x080B3E20`: Tier 1 cyclic 8-step figure-8 patrol relative to enemy side
-- (dx_dir: 1 = outward / +facing, -1 = inward / -facing; dy: +1 = down, -1 = up).
local REMOBIT_T1_STEPS: { { number } } = {
    { -1, 0 },
    { 0, 1 },
    { 1, 0 },
    { 0, 1 },
    { -1, 0 },
    { 0, -1 },
    { 1, 0 },
    { 0, -1 },
}

local function column_has_enemy_panel(side: number, col: number): boolean
    if col < 1 or col > 6 then
        return false
    end
    local opp_side = bit32.bxor(side, 1)
    for py = 1, 3 do
        local p = field.panel(col, py)
        if p and p.alliance == opp_side then
            return true
        end
    end
    return false
end

local function can_enter_remobit_panel(alliance: number, nx: number, ny: number): boolean
    return field.valid(nx, ny) and column_has_enemy_panel(alliance, nx)
end

local REMOBIT_DRONE_OBJ = new.kind {
    id = "field/remobit-drone",
    pool = "attack",
    state = {
        tier = "u8",
        phase = "u8",
        step_idx = "u8",
        vert_dir = "u8",
        horiz_dir = "u8",
        axis = "u8",
        timer = "u16",
        target_coord = "i32",
        vel = "i32",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: RemobitDroneState
            local tier = math.clamp(s.tier, 1, 3)
            me.visible = true
            local sp = me.sprite
            sp:load(REMOBIT_SPRITE)
            sp.shadow = "ground"
            sp.palette = (tier - 1) * 2
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            -- AE2E `Atk6C` (`0x080B3D88..0x080B3DBE`): start at `z = 0x28_0000` (40 px) and descend 1 px/f to `z = 0`.
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x28_0000)
            s.phase = 0
            s.step_idx = 0
            s.vert_dir = 0
            s.horiz_dir = 0
            s.axis = 0
            s.timer = 0
            s.target_coord = 0
            s.vel = 0
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local box = me.related1
            if battle.over() or box == nil or not box.active or box.hp <= 0 then
                if not battle.over() then
                    -- AE2E `Atk6C` (`0x080B3D1C..0x080B3D2C`): spawn `Eff00[0]` blast at `z + 0x48_0000`.
                    local p = me.pos
                    battle.effect(Vec3.new(p.x, p.y, int.i32(p.z + 0x48_0000)), BLAST_FX)
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: RemobitDroneState
            local tier = math.clamp(s.tier, 1, 3)
            local speed = REMOBIT_SPEEDS[tier] or 0x4CCC

            local function start_glide(nx: number, ny: number, horiz: boolean)
                local tx, ty = field.center(nx, ny)
                if horiz then
                    s.target_coord = tx
                    s.vel = if tx < me.pos.x then -speed else speed
                    s.phase = 2
                else
                    s.target_coord = ty
                    s.vel = if ty < me.pos.y then -speed else speed
                    s.phase = 3
                end
            end

            if s.phase == 0 then
                -- AE2E `Atk6C` (`0x080B3DAC..0x080B3DBE`): descend `z` by `1` px/f (`40`f) until `z == 0`.
                local p = me.pos
                local nz = int.i32(p.z - 0x01_0000)
                if nz <= 0 then
                    me.pos = Vec3.new(p.x, p.y, 0)
                    s.phase = 4
                    s.timer = 30
                else
                    me.pos = Vec3.new(p.x, p.y, nz)
                end
            elseif s.phase == 1 then
                local moved = false
                if tier == 1 then
                    for _ = 1, #REMOBIT_T1_STEPS do
                        local dir_pair = REMOBIT_T1_STEPS[s.step_idx + 1]
                        s.step_idx = (s.step_idx + 1) % #REMOBIT_T1_STEPS
                        local nx = me.panel_x + dir_pair[1] * me.facing
                        local ny = me.panel_y + dir_pair[2]
                        if can_enter_remobit_panel(me.alliance, nx, ny) then
                            start_glide(nx, ny, dir_pair[1] ~= 0)
                            moved = true
                            break
                        end
                    end
                else
                    if s.axis == 0 then
                        local dy = if s.vert_dir == 0 then 1 else -1
                        if can_enter_remobit_panel(me.alliance, me.panel_x, me.panel_y + dy) then
                            start_glide(me.panel_x, me.panel_y + dy, false)
                            moved = true
                        else
                            s.vert_dir = 1 - s.vert_dir
                            s.axis = 1
                        end
                    end
                    if not moved and s.axis == 1 then
                        local dx = if s.horiz_dir == 0 then -me.facing else me.facing
                        if can_enter_remobit_panel(me.alliance, me.panel_x + dx, me.panel_y) then
                            start_glide(me.panel_x + dx, me.panel_y, true)
                            moved = true
                        else
                            s.horiz_dir = 1 - s.horiz_dir
                            dx = if s.horiz_dir == 0 then -me.facing else me.facing
                            if can_enter_remobit_panel(me.alliance, me.panel_x + dx, me.panel_y) then
                                start_glide(me.panel_x + dx, me.panel_y, true)
                                moved = true
                            end
                        end
                        s.axis = 0
                    end
                end
                if not moved then
                    s.phase = 4
                    s.timer = 30
                end
            elseif s.phase == 2 then
                local p = me.pos
                local nx = int.i32(p.x + s.vel)
                local arrived = (s.vel > 0 and nx >= s.target_coord) or (s.vel < 0 and nx <= s.target_coord) or s.vel == 0
                if arrived then
                    me.pos = Vec3.new(s.target_coord, p.y, 0)
                    me:set_panel_from_coordinates()
                    s.phase = 4
                    s.timer = 30
                else
                    me.pos = Vec3.new(nx, p.y, 0)
                    me:set_panel_from_coordinates()
                end
            elseif s.phase == 3 then
                local p = me.pos
                local ny = int.i32(p.y + s.vel)
                local arrived = (s.vel > 0 and ny >= s.target_coord) or (s.vel < 0 and ny <= s.target_coord) or s.vel == 0
                if arrived then
                    me.pos = Vec3.new(p.x, s.target_coord, 0)
                    me:set_panel_from_coordinates()
                    s.phase = 4
                    s.timer = 30
                else
                    me.pos = Vec3.new(p.x, ny, 0)
                    me:set_panel_from_coordinates()
                end
            elseif s.phase == 4 then
                s.timer -= 1
                if s.timer == 0 then
                    -- AE2E `Atk6C` (`0x080B40F6` / `0x080B41BC`): ONLY strike & break solid OPPONENT-owned panels!
                    local dx, dy = me.panel_x, me.panel_y
                    local cur_pnl = field.panel(dx, dy)
                    if cur_pnl and cur_pnl.alliance ~= me.alliance and field.solid(dx, dy) then
                        hitbox.spawn(me, {
                            panel_x = dx,
                            panel_y = dy,
                            element = 3,
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.elec,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        local cx, cy = field.center(dx, dy)
                        battle.effect(Vec3.new(cx, cy, 0), REMOBIT_BOLT_FX)
                        battle.play_sound(LIGHTNING_SOUND)
                        local broke = field.break_empty(dx, dy)
                        local cracked = (not broke) and field.crack(dx, dy)
                        if broke or cracked then
                            battle.play_sound(CRACK_SOUND)
                        end
                    end
                    s.phase = 5
                    s.timer = 30
                end
            else
                s.timer -= 1
                if s.timer == 0 then
                    s.phase = 1
                end
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

-- AE2E `Eff29[2]` (`0x080BD560`): `"04-13"` `anim 5` antenna/signal overlay attached to landed `REMOBIT_BOX_OBJ`.
local REMOBIT_ANTENNA_OBJ = new.kind {
    id = "field/remobit-antenna",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        local box = me.related1
        if l == "init" then
            if battle.over() or not box or not box.active then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(REMOBIT_SPRITE)
            sp.shadow = "with_sprite"
            sp.palette = 0
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 5, 0xFF
            me.pos = box.pos
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() or not box or not box.active or box.lifecycle == "destroy" or box.hp <= 0 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.pos = box.pos
            if not battle.dimmed() then
                me:update_sprite()
            end
        else
            me:destroy()
        end
    end,
}

type RemobitBoxState = { tier: number, drop_ticks: number } & PoltrgstState

local function destroy_remobit_box_blast(me: Object, s: RemobitBoxState)
    poltrgst.cleanup(s)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    obstacle.unregister(me)
    battle.play_sound(BLAST_SOUND)
    local fx = battle.effect(me.pos, BLAST_FX)
    if fx and battle.dimmed() then
        fx.run_while_dimmed = true
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local REMOBIT_BOX_OBJ = new.kind {
    id = "field/remobit-box",
    pool = "attack",
    state = poltrgst.mixin({ tier = "u8", drop_ticks = "u8" }),
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: RemobitBoxState
            local tier = math.clamp(s.tier, 1, 3)
            me.visible = true
            local sp = me.sprite
            sp:load(REMOBIT_SPRITE)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            sp.palette = (tier - 1) * 2
            me.anim, me.anim_loaded = 4, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0xA0_0000)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            -- AE2E `0x080B4208`: HP = 40 / 10 / 100!
            local hp = if tier == 1 then 40 elseif tier == 2 then 10 else 100
            me.hp, me.max_hp = hp, hp
            me.timer = 6000
            s.drop_ticks = 20
            s.pg_phase = 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision.self_damage = 0
            -- AE2E `0x080B42B4` / `0x080B436E`: collision stays inactive until solid landing.
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            local s = me.state :: RemobitBoxState
            if poltrgst.step(me, s, s.drop_ticks == 0, destroy_remobit_box_blast) then
                if me.lifecycle == "update" and me.visible then
                    me:update_sprite_while_dimmed()
                end
                return
            end
            if s.drop_ticks > 0 then
                s.drop_ticks -= 1
                me.pos = Vec3.new(me.pos.x, me.pos.y, s.drop_ticks * 0x08_0000)
                if s.drop_ticks == 0 then
                    -- AE2E `0x080B4354..0x080B439A`: heavy landing always shakes `(2, 30)` before solid check!
                    battle.shake_camera(2, 30)
                    if not field.solid(me.panel_x, me.panel_y) then
                        destroy_remobit_box_blast(me, s)
                        return
                    end
                    c:set_region(regions.single)
                    battle.play_sound(PRISM_LAND_SOUND)
                    local ant = battle.spawn(REMOBIT_ANTENNA_OBJ, me.pos)
                    if ant then
                        ant.alliance = me.alliance
                        ant.related1 = me
                    end
                    local drone = battle.spawn(REMOBIT_DRONE_OBJ)
                    if drone then
                        -- AE2E `Atk6C` (`0x080B3DA0`): always starts at enemy back corner `(6, 1)` / `(1, 1)`!
                        drone.panel_x = if me.alliance == 0 then 6 else 1
                        drone.panel_y = 1
                        drone.alliance, drone.flip = me.alliance, me.flip
                        drone.element = 3
                        drone:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        drone.related1 = me
                        ;(drone.state :: RemobitDroneState).tier = s.tier
                    end
                end
                c:present()
                if battle.dimmed() then
                    me:update_sprite_while_dimmed()
                else
                    me:update_sprite()
                end
                return
            end
            if me:take_damage(0) < 0 then
                me.hp = 0
            end
            me:hit_spark()
            if battle.over() or me.hp <= 0 or not field.solid(me.panel_x, me.panel_y) then
                destroy_remobit_box_blast(me, s)
                return
            end
            if battle.dimmed() then
                c:present()
                me:update_sprite_while_dimmed()
                return
            end
            me.timer -= 1
            if me.timer <= 0 then
                poltrgst.cleanup(s)
                c:set_region(nil)
                obstacle.unregister(me)
                battle.effect(me.pos, PUFF_FX)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c:present()
            me:update_sprite()
        else
            poltrgst.cleanup(me.state)
            me:destroy()
        end
    end,
}

return {
    SATELIT_OBJ = SATELIT_OBJ,
    REMOBIT_BOX_OBJ = REMOBIT_BOX_OBJ,
}
