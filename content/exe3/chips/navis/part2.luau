--!strict
-- EXE3 Navi Chips Part 2 (36 chips, ROM-verified against A6BE `bn3.gba`):
--   DesrtMan V1-V5, FlamMan V1-V5, DrillMan V1-V5, MetalMan V1-V5,
--   KingMan V1-V5, DarkMan V1-V5, JapanMan V1-V5, Punk.

local api = require("../../rules/api")
local collision = require("../../rules/collision")
local h = require("./helpers")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")
local statuses = require("../../rules/status")

-- =============================================================================
-- 10. DesrtMan (V1-V5, 0x0F7..0x0FB): A6BE Actor 0x28 (`0x080C0E60`) -> Atk `0x4B` (`0x080DF428`).
--     Emerges on user panel (`with_sprite`, SFX `0x11B`, aborts to `LEAVE` on hole!),
--     spawns 2 Sand Fist projectiles at `(x+dir, y-1)` and `(x+dir, y+1)` if solid,
--     polls 3-tick newly-pressed chord `A + Forward + Down` (upper) / `A + Forward + Up`
--     (lower) during windup (`15t` emerge + `21t` hold + `12t` `anim 6/7` -> SFX `0xBD`,
--     `vx = 0x05_0000` straight or `(0x04_4997, ±0x02_928D)` diagonal), overwrites every
--     crossed solid panel to `"sand"`, re-arms `collision.piercing` (`sparks.heavy`, `hit_mod = 3`)
--     on each new panel, and waits for both fists to exit before sinking!
-- =============================================================================
type DesrtState = { fists_done: number, pal_tick: number }

type DesrtFistState = {
    lower: boolean,
    sub: number, -- 0=emerge(15t), 1=poll(21t), 2=launch_anim(12t), 3=flying
    tick: number,
    pal_tick: number,
    diag: number, -- 0=straight, 1=up-fwd, 2=down-fwd
    chord_timer: number,
    chord_mask: number,
    vx: number,
    vy: number,
    last_px: number,
    last_py: number,
}

local function notify_desrt_fist_done(me: Object)
    local ctrl = me.related1
    if ctrl and ctrl.active then
        local ds = ctrl.state :: DesrtState
        ds.fists_done = math.min(2, ds.fists_done + 1)
    end
end

local function poll_desrt_fist_input(me: Object, s: DesrtFistState)
    if s.diag ~= 0 then
        return
    end
    local owner = battle.player(me.alliance)
    if not owner then
        return
    end
    local fwd_key: Key = if me.alliance == 0 then "right" else "left"
    local v_key: Key = if s.lower then "up" else "down"
    local pressed = 0
    if owner:dimmed_pressed("a") then
        pressed = bit32.bor(pressed, 1)
    end
    if owner:dimmed_pressed(fwd_key) then
        pressed = bit32.bor(pressed, 2)
    end
    if owner:dimmed_pressed(v_key) then
        pressed = bit32.bor(pressed, 4)
    end
    if s.chord_timer > 0 then
        s.chord_timer -= 1
        s.chord_mask = bit32.bor(s.chord_mask, pressed)
    elseif pressed ~= 0 then
        s.chord_mask = pressed
        s.chord_timer = 2
    else
        s.chord_mask = 0
    end
    if s.chord_mask == 7 then
        s.diag = if s.lower then 1 else 2
        battle.play_sound(h.GAUGE_FULL_SOUND)
    end
end

local DESRT_FIST_KIND = new.kind {
    id = "navis/desrtman-fist",
    pool = "attack",
    state = {
        lower = "bool",
        sub = "u8",
        tick = "u8",
        pal_tick = "u8",
        diag = "u8",
        chord_timer = "u8",
        chord_mask = "u8",
        vx = "i32",
        vy = "i32",
        last_px = "u8",
        last_py = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                notify_desrt_fist_done(me)
                me:free()
                return
            end
            local s = me.state :: DesrtFistState
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.DESRTMAN_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = 0
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = if s.lower then 10 else 9, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.sub = 0
            s.tick = 14
            s.pal_tick = 0
            s.diag = 0
            s.chord_timer = 0
            s.chord_mask = 0
            s.vx, s.vy = 0, 0
            s.last_px, s.last_py = me.panel_x, me.panel_y
            if not me:create_collision() then
                notify_desrt_fist_done(me)
                me:free()
                return
            end
            -- ROM 0x080DF4A2: collision active from spawn (`row 0x12`, `attack`, `sparks.shock`, `z = 0x10`, `hit_mod = 3`)!
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision.hits_while_dimmed = true
            me.collision:set_hit_effect(sparks.shock)
            me.collision:set_region(regions.single)
            me.collision:present()
            if field.solid(me.panel_x, me.panel_y) then
                field.overwrite(me.panel_x, me.panel_y, "sand", nil)
            end
            battle.play_sound(h.SAND_EMERGE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                notify_desrt_fist_done(me)
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: DesrtFistState
            if s.sub == 0 then
                if s.tick > 0 then
                    s.tick -= 1
                else
                    s.sub = 1
                    s.tick = 20
                end
            elseif s.sub == 1 then
                poll_desrt_fist_input(me, s)
                if s.tick > 0 then
                    s.tick -= 1
                else
                    s.sub = 2
                    s.tick = 11
                    me.sprite.palette = 0
                    me.anim, me.anim_loaded = if s.lower then 7 else 6, 0xFF
                end
            elseif s.sub == 2 then
                poll_desrt_fist_input(me, s)
                if s.tick > 0 then
                    s.tick -= 1
                else
                    -- ROM 0x080DF5C8..0x080DF606: launch with exact `16.16` velocity + SFX `0xBD`!
                    local dir = if me.alliance == 0 then 1 else -1
                    if s.diag == 0 then
                        s.vx = 0x00050000 * dir
                        s.vy = 0
                    elseif s.diag == 1 then
                        s.vx = 0x00044997 * dir
                        s.vy = -0x0002928D
                    else
                        s.vx = 0x00044997 * dir
                        s.vy = 0x0002928D
                    end
                    battle.play_sound(h.CLAW_SOUND)
                    s.sub = 3
                end
            else
                local p = me.pos
                local nx = int.i32(p.x + s.vx)
                local ny = int.i32(p.y + s.vy)
                me.pos = Vec3.new(nx, ny, 0)
                local px, py = field.panel_at(nx, ny, me.alliance)
                if not field.valid(px, py) then
                    c:set_region(nil)
                    h.dim_effect(Vec3.new(nx, ny, 0x10_0000), h.GUTS_WARP_FX)
                    notify_desrt_fist_done(me)
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x, me.panel_y = px, py
                c.panel_x, c.panel_y = px, py
                if px ~= s.last_px or py ~= s.last_py then
                    s.last_px, s.last_py = px, py
                    c:set_region(regions.single)
                end
            end
            if field.solid(me.panel_x, me.panel_y) then
                field.overwrite(me.panel_x, me.panel_y, "sand", nil)
            end
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local DESRTMAN_KIND = new.kind {
    id = "navis/desrtman-controller",
    pool = "effect",
    state = { fists_done = "u8", pal_tick = "u8" },
    update = h.navi_phases {
        name = "DesrtMan",
        appear = h.appear_desrtman(),
        effect = function(me: Object)
            local s = me.state :: DesrtState
            if me.phase_init == 0 then
                me.timer = 20
                s.fists_done = 0
                s.pal_tick = 41
                local fx = me.panel_x + me.facing
                for _, info in { { dy = -1, lower = false }, { dy = 1, lower = true } } do
                    local fy = me.panel_y + info.dy
                    if field.valid(fx, fy) and field.solid(fx, fy) then
                        local fist = battle.spawn(DESRT_FIST_KIND)
                        if fist then
                            fist.panel_x, fist.panel_y = fx, fy
                            fist.alliance, fist.flip = me.alliance, me.flip
                            fist.related1 = me
                            fist.run_while_dimmed = true
                            fist:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            ;(fist.state :: DesrtFistState).lower = info.lower
                        else
                            s.fists_done += 1
                        end
                    else
                        s.fists_done += 1
                    end
                end
                me.phase_init = 4
            end
            s.pal_tick += 1
            me.sprite.palette = (s.pal_tick // 8) % 3
            me:update_sprite_while_dimmed()
            if me.timer > 0 then
                me.timer -= 1
            elseif s.fists_done >= 2 then
                h.end_navi(me)
            end
        end,
        leave = h.leave_desrtman(),
    },
}

-- =============================================================================
-- 11. FlamMan (V1-V5, 0x101..0x105): A6BE Actor 0x3B (`0x080C6038`) -> Atk `0x6A` (`0x080E344C`).
--     Checks user solid panel at end of APPEAR (`38t`, `with_sprite`), spawns `42t`
--     Fire Pillars (`10-22`, SFX `0x80`, `collision.piercing`, `element = 1` Fire, `hit_mod = 3`)
--     starting at `(x+dir, y)` every `20f` (stops on holes!).
--     Supports BOTH normal Up/Down steering AND `0x080C634A` `B + D-pad` command mode:
--       - Holding `B + D-pad` during `APPEAR` / `anim 3` (`59f` window) records Up / Forward / Down
--         direction counts (`1x` -> Wave 0 `(dx=+1, dy=-1/0/+1)`; `2x` -> Wave 1 `(dx=+2, dy=-2..-1 / 0 / +1..+2)`
--         gated by solid Wave 0 parent tile)!
-- =============================================================================
type FlamPillarState = { sub: number, timer: number, hit_done: boolean }

local FLAM_PILLAR_KIND = new.kind {
    id = "navis/flamman-pillar",
    pool = "attack",
    state = { sub = "u8", timer = "u8", hit_done = "bool" },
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
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local s = me.state :: FlamPillarState
            s.sub = 0
            s.timer = 2
            s.hit_done = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision.element = 1 -- fire
            me.collision.hits_while_dimmed = true
            me.collision:set_hit_effect(sparks.fire)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(h.DAMAGE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: FlamPillarState
            if not s.hit_done and c.hit_flags ~= 0 then
                s.hit_done = true
                c:set_region(nil)
            end
            if s.sub == 0 then
                if s.timer > 0 then
                    s.timer -= 1
                else
                    s.sub = 1
                    s.timer = 36
                    me.anim, me.anim_loaded = 1, 0xFF
                end
            elseif s.sub == 1 then
                if s.timer > 0 then
                    s.timer -= 1
                else
                    s.sub = 2
                    s.timer = 2
                    me.anim, me.anim_loaded = 2, 0xFF
                end
            else
                if s.timer > 0 then
                    s.timer -= 1
                else
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
            end
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

-- `08-05` `anim 13` mouth breath flame overlay (`Effect 0x1D`, `0x080EFEE4`, active during first 20t of `anim 6`).
type FlamBreathState = { stage: number, timer: number }

local FLAM_BREATH_KIND = new.kind {
    id = "navis/flamman-breath",
    pool = "effect",
    state = { stage = "u8", timer = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.FLAMMAN_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 21, 0xFF
            local s = me.state :: FlamBreathState
            s.stage = 0
            s.timer = 7
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: FlamBreathState
            local owner = me.related1
            if s.stage == 0 then
                s.timer -= 1
                if not (owner and owner.active and owner.anim == 6) then
                    me.anim, me.anim_loaded = 23, 0xFF
                    s.stage = 2
                    s.timer = 6
                elseif s.timer == 0 then
                    me.anim, me.anim_loaded = 22, 0xFF
                    s.stage = 1
                end
            elseif s.stage == 1 then
                if not (owner and owner.active and owner.anim == 6) then
                    me.anim, me.anim_loaded = 23, 0xFF
                    s.stage = 2
                    s.timer = 6
                end
            else
                s.timer -= 1
                if s.timer == 0 then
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

type FlamState = {
    cmd_mode: boolean,
    prev_dir: number,
    up_cnt: number,
    fwd_cnt: number,
    down_cnt: number,
    steer_dy: number,
    stopped: boolean,
    step_cd: number,
    cur_x: number,
    cur_y: number,
    wave: number,
    w0_up: boolean,
    w0_fwd: boolean,
    w0_down: boolean,
}

local function poll_flam_cmd(me: Object, reset: boolean)
    local s = me.state :: FlamState
    if reset then
        s.cmd_mode = false
        s.prev_dir = 0
        s.up_cnt = 0
        s.fwd_cnt = 0
        s.down_cnt = 0
    end
    local owner = battle.player(me.alliance)
    if not owner then
        return
    end
    local fwd_key: Key = if me.alliance == 0 then "right" else "left"
    local back_key: Key = if me.alliance == 0 then "left" else "right"
    local up = owner:dimmed_held("up")
    local down = owner:dimmed_held("down")
    local fwd = owner:dimmed_held(fwd_key)
    local back = owner:dimmed_held(back_key)
    local any_dpad = up or down or fwd or back
    if not s.cmd_mode then
        if owner:dimmed_held("b") and any_dpad then
            s.cmd_mode = true
        else
            return
        end
    end
    -- ROM 0x080C64BA (`[0x080C64D4]`): 8-way compass code (`1=Up, 2=Up+Fwd, 3=Fwd, 4=Down+Fwd, 5=Down, 6=Down+Back, 7=Back, 8=Up+Back`).
    local dir_code = 0
    if not (fwd and back) and not (up and down) then
        if up and fwd then
            dir_code = 2
        elseif up and back then
            dir_code = 8
        elseif up then
            dir_code = 1
        elseif down and fwd then
            dir_code = 4
        elseif down and back then
            dir_code = 6
        elseif down then
            dir_code = 5
        elseif fwd then
            dir_code = 3
        elseif back then
            dir_code = 7
        end
    end
    if dir_code ~= s.prev_dir then
        s.prev_dir = dir_code
        if dir_code == 1 and s.up_cnt < 2 then
            s.up_cnt += 1
        elseif dir_code == 3 and s.fwd_cnt < 2 then
            s.fwd_cnt += 1
        elseif dir_code == 5 and s.down_cnt < 2 then
            s.down_cnt += 1
        end
    end
end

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
    state = {
        cmd_mode = "bool",
        prev_dir = "u8",
        up_cnt = "u8",
        fwd_cnt = "u8",
        down_cnt = "u8",
        steer_dy = "i8",
        stopped = "bool",
        step_cd = "u8",
        cur_x = "i8",
        cur_y = "i8",
        wave = "u8",
        w0_up = "bool",
        w0_fwd = "bool",
        w0_down = "bool",
    },
    update = h.navi_phases {
        name = "FlamMan",
        appear = h.appear_shader(h.FLAMMAN_SPRITE, 5, 6, 0, 32, function(me: Object, t: number)
            if t == 0 then
                h.spawn_synced_overlay(
                    me,
                    h.FLAMMAN_SPRITE,
                    7,
                    { dy = -0x01_0000, dz = -0x01_0000, flip = bit32.bxor(me.alliance, 1), alpha_only = true }
                )
            end
            poll_flam_cmd(me, t == 0)
        end, false),
        effect = function(me: Object)
            local s = me.state :: FlamState
            if me.phase_init == 0 then
                if not h.user_panel_solid(me) then
                    h.end_navi(me)
                    return
                end
                me.timer = 0
                h.set_navi_anim(me, 3)
                s.steer_dy = 0
                s.stopped = false
                s.step_cd = 20
                s.cur_x = me.panel_x + me.facing
                s.cur_y = me.panel_y
                s.wave = 0
                s.w0_up, s.w0_fwd, s.w0_down = false, false, false
                me.phase_init = 4
            end
            local t = me.timer
            if t < 21 then
                poll_flam_cmd(me, false)
            elseif t == 21 then
                h.set_navi_anim(me, 4)
            elseif t == 37 then
                -- ROM 0x080C6218: `anim = 6` (`91t`: `90..0`), `step_cd = 20`, mouth flame (`anim 13` 20t), 1st pillar!
                h.set_navi_anim(me, 6)
                s.step_cd = 20
                local bpx, bpy = me.panel_x + me.facing, me.panel_y
                local bx: number, by: number
                if field.valid(bpx, bpy) then
                    bx, by = field.center(bpx, bpy)
                else
                    bx, by = int.i32(me.pos.x + 0x28_0000 * me.facing), me.pos.y
                end
                local breath = battle.spawn(FLAM_BREATH_KIND, Vec3.new(bx, by, 0))
                if breath then
                    breath.alliance = me.alliance
                    breath.related1 = me
                    breath.run_while_dimmed = true
                end
                if not spawn_flam_pillar(me, s.cur_x, s.cur_y) then
                    s.stopped = true
                end
            elseif t > 37 then
                if t == 57 then
                    -- ROM 0x080C626E (`timer == 70`): switch to `anim 5` after 20t breath!
                    h.set_navi_anim(me, 5)
                end
                -- ROM 0x080C6382: step flame trail / command waves every 20t!
                if not s.stopped then
                    if not s.cmd_mode and s.steer_dy == 0 then
                        local owner = battle.player(me.alliance)
                        if owner then
                            if owner:dimmed_held("up") then
                                s.steer_dy = -1
                            elseif owner:dimmed_held("down") then
                                s.steer_dy = 1
                            end
                        end
                    end
                    s.step_cd -= 1
                    if s.step_cd == 0 then
                        s.step_cd = 20
                        if s.cmd_mode then
                            if s.wave == 0 then
                                s.wave = 1
                                local x1 = s.cur_x + me.facing
                                if s.up_cnt >= 1 then
                                    s.w0_up = spawn_flam_pillar(me, x1, s.cur_y - 1)
                                end
                                if s.fwd_cnt >= 1 then
                                    s.w0_fwd = spawn_flam_pillar(me, x1, s.cur_y)
                                end
                                if s.down_cnt >= 1 then
                                    s.w0_down = spawn_flam_pillar(me, x1, s.cur_y + 1)
                                end
                            else
                                local x2 = s.cur_x + me.facing * 2
                                if s.up_cnt >= 2 and s.w0_up then
                                    spawn_flam_pillar(me, x2, s.cur_y - 2)
                                    spawn_flam_pillar(me, x2, s.cur_y - 1)
                                end
                                if s.fwd_cnt >= 2 and s.w0_fwd then
                                    spawn_flam_pillar(me, x2, s.cur_y)
                                end
                                if s.down_cnt >= 2 and s.w0_down then
                                    spawn_flam_pillar(me, x2, s.cur_y + 1)
                                    spawn_flam_pillar(me, x2, s.cur_y + 2)
                                end
                                s.stopped = true
                            end
                        else
                            local ny = s.cur_y + s.steer_dy
                            if ny >= 1 and ny <= 3 then
                                s.cur_y = ny
                            end
                            s.steer_dy = 0
                            s.cur_x += me.facing
                            if not spawn_flam_pillar(me, s.cur_x, s.cur_y) then
                                s.stopped = true
                            end
                        end
                    end
                end
            end
            me:update_sprite_while_dimmed()
            me.timer = t + 1
            -- ROM 0x080C6280..0x080C629C: wait at least `37 + 91 = 128t` AND until `stopped`!
            if me.timer >= 128 and s.stopped then
                h.end_navi(me)
            end
        end,
        leave = h.leave_shader_alpha(5, 0),
    },
}

-- =============================================================================
-- 12. DrillMan (V1-V5, 0x106..0x10A): A6BE Actor 0x37 (`0x080C4F00`)
--     + Fx `0x1B` (`0x080EFBA0`) + Atk `0x64` (`0x080E2700`) + Atk `0x65` (`0x080E293C`)
--     + Atk `0x5F` (`0x080E1E78`).
--     3 distinct ROM phases (`appear = nil`, DrillMan body uses `with_sprite`):
--       (1) Shuffled back-column horizontal drills (`t = 20, 40, 60`, `18t` erupt at `1 px/f`
--           with `08-06` `anim 6 -> 7` dirt + `0x12C`, then `8 px/f` across field; one random
--           row carries `DrillMan` `anim 5` + nose-cone `anim 11 -> 13`, others `anim 14 -> 15`;
--           `collision.thrown_piercing` `0x1C`, `sparks.shock` `0x02`, `hit_mod = 3`).
--       (2) After `31t` pause, up to 3 distinct enemy-area vertical drills (`31t` `8f`-blink
--           highlight -> `15t` `anim 10` eruption with `DrillMan` `anim 4` on slot 1, `0xF3 + 0x12C`,
--           `field.break_panel` + `PUFF_FX`, `h.THROWN_PIERCING_BREAK` `0x1A`, `sparks.shock` ->
--           `+10 px/f` sky ascent in `anim 12` to `z > 160px`).
--       (3) After `11t` pause + `shake_camera(1, 10)`, up to 3 falling boulders (`10-35` `anim 0`,
--           `z = 160px`, `gz = 0x1000`, `collision.piercing` `0x12`, `sparks.roll` `0x08` armed below
--           `z < 30px`, shattering into 2 arcing `10-35` `anim 1` shards + `0x95` on hit/solid land)!
-- =============================================================================
type DrillRubbleState = { vx: number, vz: number, blinking: boolean, timer: number }

local DRILL_RUBBLE_KIND = new.kind {
    id = "navis/drillman-rubble",
    pool = "effect",
    state = { vx = "i32", vz = "i32", blinking = "bool", timer = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.DRILL_BOULDER_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 1, 0xFF
            local s = me.state :: DrillRubbleState
            s.blinking = false
            s.timer = 0
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: DrillRubbleState
            if s.blinking then
                if s.timer == 0 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                s.timer -= 1
                me.visible = bit32.band(s.timer, 2) ~= 0
                me:update_sprite_while_dimmed()
                return
            end
            local nx = int.i32(me.pos.x + s.vx)
            local nz = int.i32(me.pos.z + s.vz)
            s.vz = int.i32(s.vz - 0x00_3000)
            if nz <= 0 then
                me.pos = Vec3.new(nx, me.pos.y, 0)
                s.blinking = true
                s.timer = 10
                me:update_sprite_while_dimmed()
                return
            end
            me.pos = Vec3.new(nx, me.pos.y, nz)
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local function spawn_boulder_rubble(boulder: Object, hit_target: boolean)
    battle.play_sound(if hit_target then h.BOULDER_HIT_SOUND else h.BOULDER_LAND_SOUND)
    local specs: { { number } } = { { 0x00_8000, 0x02_8000 }, { -0x00_8000, 0x03_0000 } }
    for _, sp in specs do
        local r = battle.spawn(DRILL_RUBBLE_KIND)
        if r then
            r.alliance = boulder.alliance
            r.pos = Vec3.new(boulder.pos.x, boulder.pos.y, math.max(0x01_0000, boulder.pos.z))
            r.run_while_dimmed = true
            local rs = r.state :: DrillRubbleState
            rs.vx = sp[1] * (if boulder.alliance == 0 then 1 else -1)
            rs.vz = sp[2]
        end
    end
end

type HorizDrillState = { is_navi: boolean, ticks: number, last_x: number, dirt_x: number, dirt_y: number }

local DRILL_HORIZ_KIND = new.kind {
    id = "navis/drillman-horiz",
    pool = "attack",
    state = { is_navi = "bool", ticks = "u8", last_x = "u8", dirt_x = "i32", dirt_y = "i32" },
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
            local flip = bit32.bxor(me.alliance, 1)
            sprite:set_flip(flip)
            me.anim, me.anim_loaded = if s.is_navi then 11 else 14, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.ticks = 0
            s.last_x = me.panel_x
            s.dirt_x = me.pos.x
            s.dirt_y = int.i32(me.pos.y - 0x01_0000)
            if s.is_navi then
                local ctrl = me.related1
                if ctrl and ctrl.active then
                    h.move_navi(ctrl, me.panel_x, me.panel_y, 0)
                    h.set_navi_anim(ctrl, 5)
                    ctrl.visible = true
                end
            end
            if not me:create_collision() then
                if s.is_navi then
                    local ctrl = me.related1
                    if ctrl and ctrl.active then
                        ctrl.visible = false
                    end
                end
                me:free()
                return
            end
            battle.play_sound(h.DRILL_SPIN_SOUND)
            h.dim_effect(Vec3.new(s.dirt_x, s.dirt_y, -0x01_0000), h.DRILL_DIRT_1_FX, flip)
            me:setup_collision(collision.breaking, collision.hits_navis, 3)
            local c = me.collision
            c.hits_while_dimmed = true
            c.element = 0
            c.hit_effect = sparks.shock
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:set_region(regions.single)
            c:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: HorizDrillState
            s.ticks += 1
            if s.ticks == 17 then
                h.dim_effect(Vec3.new(s.dirt_x, s.dirt_y, -0x01_0000), h.DRILL_DIRT_2_FX, bit32.bxor(me.alliance, 1))
            end
            local dir = if me.alliance == 0 then 1 else -1
            local step_x = if s.ticks <= 18 then (0x01_0000 * dir) else (0x08_0000 * dir)
            if s.ticks == 18 then
                me.anim, me.anim_loaded = if s.is_navi then 13 else 15, 0xFF
            end
            local nx = int.i32(me.pos.x + step_x)
            me.pos = Vec3.new(nx, me.pos.y, 0)
            local ctrl = me.related1
            if s.is_navi and ctrl and ctrl.active then
                ctrl.pos = me.pos
            end
            local px, py = field.panel_at(nx, me.pos.y, me.alliance)
            if not field.valid(px, py) then
                if s.is_navi and ctrl and ctrl.active then
                    ctrl.visible = false
                end
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.panel_x, me.panel_y = px, py
            c.panel_x, c.panel_y = px, py
            if px ~= s.last_x then
                s.last_x = px
                c:set_region(regions.single)
            end
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type VertDrillState = { is_navi: boolean, sub: number, timer: number, mole_multi: boolean }

local DRILL_VERT_KIND = new.kind {
    id = "navis/drillman-vert",
    pool = "attack",
    state = { is_navi = "bool", sub = "u8", timer = "u8", mole_multi = "bool" },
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
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.thrown_break, collision.hits_navis, 3)
            local c = me.collision
            c.hits_while_dimmed = true
            c.element = 0
            c.hit_effect = sparks.shock
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:set_region(nil)
            c:present()
            local s = me.state :: VertDrillState
            s.sub = 0
            s.timer = 31
            s.mole_multi = false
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
            local s = me.state :: VertDrillState
            if c.hit_flags ~= 0 and not s.mole_multi then
                c:set_region(nil)
            end
            local ctrl = me.related1
            if s.sub == 0 then
                local elapsed = 31 - s.timer
                if bit32.band(bit32.rshift(elapsed, 3), 1) == 0 then
                    field.highlight(me.panel_x, me.panel_y)
                end
                s.timer -= 1
                if s.timer == 0 then
                    me.visible = true
                    if s.is_navi and ctrl and ctrl.active then
                        h.move_navi(ctrl, me.panel_x, me.panel_y, 0)
                        h.set_navi_anim(ctrl, 4)
                        ctrl.visible = true
                    end
                    battle.play_sound(h.DRILL_ERUPT_SOUND)
                    battle.play_sound(h.DRILL_SPIN_SOUND)
                    -- E3-09 (JP GBA / Legacy Collection): vertical drill continuously multi-hits (14x) an
                    -- underground (`Mole` / `submerged`) enemy Navi on this panel without mercy flashing.
                    local opp = battle.player(bit32.bxor(me.alliance, 1))
                    if
                        opp
                        and opp.active
                        and not opp:status("dead")
                        and opp.panel_x == me.panel_x
                        and opp.panel_y == me.panel_y
                        and opp:status("submerged")
                    then
                        s.mole_multi = true
                        me:reset_collision_types(collision.thrown_break, collision.hits_navis, 0)
                        c.hits_while_dimmed = true
                        c.hit_effect = sparks.shock
                    end
                    c:set_region(regions.single)
                    local p = field.panel(me.panel_x, me.panel_y)
                    if p and field.solid(me.panel_x, me.panel_y) and p.kind ~= "metal" then
                        field.break_panel(me.panel_x, me.panel_y)
                        h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x01_0000), h.CLAW_OUT_FX)
                    end
                    s.sub = 1
                    s.timer = if s.mole_multi then 14 else 15
                end
            elseif s.sub == 1 then
                s.timer -= 1
                if s.timer == 0 then
                    me.anim, me.anim_loaded = 12, 0xFF
                    if s.is_navi or s.mole_multi then
                        c:set_region(nil)
                    end
                    s.sub = 2
                end
            else
                local nz = int.i32(me.pos.z + 0x0A_0000)
                me.pos = Vec3.new(me.pos.x, me.pos.y, nz)
                if s.is_navi and ctrl and ctrl.active then
                    ctrl.pos = me.pos
                end
                if nz > 0xA0_0000 then
                    if s.is_navi and ctrl and ctrl.active then
                        ctrl.visible = false
                    end
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            c:present()
            if me.visible then
                me:update_sprite_while_dimmed()
            end
        else
            me:destroy()
        end
    end,
}

type BoulderState = { vz: number }

local DRILL_BOULDER_KIND = new.kind {
    id = "navis/drillman-boulder",
    pool = "attack",
    state = { vz = "i32" },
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
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0xA0_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            local c = me.collision
            c.hits_while_dimmed = true
            c.element = 0
            c.hit_effect = sparks.roll
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:set_region(nil)
            c:present()
            ;(me.state :: BoulderState).vz = 0
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                spawn_boulder_rubble(me, true)
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: BoulderState
            s.vz = int.i32(s.vz + 0x00_1000)
            local nz = int.i32(me.pos.z - s.vz)
            if nz <= 0 then
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                if field.solid(me.panel_x, me.panel_y) then
                    spawn_boulder_rubble(me, false)
                else
                    h.dim_effect(me.pos, h.CLAW_OUT_FX)
                end
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.pos = Vec3.new(me.pos.x, me.pos.y, nz)
            if nz < 0x1E_0000 then
                c:set_region(regions.single)
            end
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type DrillState = {
    rows: { number },
    row_count: number,
    navi_slot: number,
    horiz_idx: number,
    stage: number, -- 0=spawning horiz, 1=waiting horiz exit, 2=31t gap, 3=waiting vert exit, 4=11t gap, 5=150t post-boulder
    wait: number,
}

local function pick_distinct_enemy_panels(side: number, solid_only: boolean, max_n: number): ({ number }, { number })
    local opp_side = bit32.bxor(side, 1)
    local pool_list: { number } = {}
    for y = 1, 3 do
        for x = 1, 6 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and p.kind ~= "missing" then
                if not solid_only or field.solid(x, y) then
                    table.insert(pool_list, bit32.bor(x, bit32.lshift(y, 4)))
                end
            end
        end
    end
    for i = #pool_list, 2, -1 do
        local j = (battle.rng_positive() % i) + 1
        pool_list[i], pool_list[j] = pool_list[j], pool_list[i]
    end
    local xs: { number } = {}
    local ys: { number } = {}
    local limit = math.min(max_n, #pool_list)
    for i = 1, limit do
        table.insert(xs, bit32.band(pool_list[i], 7))
        table.insert(ys, bit32.rshift(pool_list[i], 4))
    end
    return xs, ys
end

local DRILLMAN_KIND = new.kind {
    id = "navis/drillman-controller",
    pool = "effect",
    state = {
        rows = "u8[3]",
        row_count = "u8",
        navi_slot = "u8",
        horiz_idx = "u8",
        stage = "u8",
        wait = "u16",
    },
    update = h.navi_phases {
        name = "DrillMan",
        effect = function(me: Object)
            local s = me.state :: DrillState
            if me.phase_init == 0 then
                -- Prepare DrillMan's `08-06` body (`with_sprite`, `0x080C4F36`), hidden until `navi_slot` erupts!
                h.begin_navi(me, h.DRILLMAN_SPRITE, 5, false, false, true)
                me.visible = false
                local back_x = if me.alliance == 0 then 1 else 6
                local avail: { number } = {}
                for row = 1, 3 do
                    if field.check(back_x, row, 0, h.ENEMY_OR_OBJECT_MASK[me.alliance]) then
                        table.insert(avail, row)
                    end
                end
                for i = #avail, 2, -1 do
                    local j = (battle.rng_positive() % i) + 1
                    avail[i], avail[j] = avail[j], avail[i]
                end
                s.row_count = #avail
                for i = 1, 3 do
                    s.rows[i] = avail[i] or 0
                end
                s.navi_slot = if s.row_count > 0 then ((battle.rng_positive() % s.row_count) + 1) else 0
                s.horiz_idx = 0
                if s.row_count > 0 then
                    s.stage = 0
                    s.wait = 20
                else
                    s.stage = 2
                    s.wait = 31
                end
                me.phase_init = 4
            end

            if s.stage == 0 then
                s.wait -= 1
                if s.wait == 0 then
                    s.horiz_idx += 1
                    local back_x = if me.alliance == 0 then 1 else 6
                    local row = s.rows[s.horiz_idx]
                    local d = battle.spawn(DRILL_HORIZ_KIND)
                    if d then
                        d.panel_x, d.panel_y = back_x, row
                        d.alliance, d.flip = me.alliance, me.flip
                        d.related1 = me
                        d.run_while_dimmed = true
                        d:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        ;(d.state :: HorizDrillState).is_navi = (s.horiz_idx == s.navi_slot)
                    end
                    if s.horiz_idx >= s.row_count then
                        s.stage = 1
                    else
                        s.wait = 20
                    end
                end
            elseif s.stage == 1 then
                local any_horiz = false
                for _, obj in battle.objects_of(DRILL_HORIZ_KIND) do
                    if obj.alliance == me.alliance then
                        any_horiz = true
                        break
                    end
                end
                if not any_horiz then
                    s.stage = 2
                    s.wait = 31
                end
            elseif s.stage == 2 then
                s.wait -= 1
                if s.wait == 0 then
                    local xs, ys = pick_distinct_enemy_panels(me.alliance, false, 3)
                    if #xs == 0 then
                        h.abort_navi(me)
                        return
                    end
                    for i = 1, #xs do
                        local v = battle.spawn(DRILL_VERT_KIND)
                        if v then
                            v.panel_x, v.panel_y = xs[i], ys[i]
                            v.alliance, v.flip = me.alliance, me.flip
                            v.related1 = me
                            v.run_while_dimmed = true
                            v:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            ;(v.state :: VertDrillState).is_navi = (i == 1)
                        end
                    end
                    s.stage = 3
                end
            elseif s.stage == 3 then
                local any_vert = false
                for _, obj in battle.objects_of(DRILL_VERT_KIND) do
                    if obj.alliance == me.alliance then
                        any_vert = true
                        break
                    end
                end
                if not any_vert then
                    s.stage = 4
                    s.wait = 11
                end
            elseif s.stage == 4 then
                s.wait -= 1
                if s.wait == 0 then
                    battle.shake_camera(1, 10)
                    local xs, ys = pick_distinct_enemy_panels(me.alliance, true, 3)
                    for i = 1, #xs do
                        local b = battle.spawn(DRILL_BOULDER_KIND)
                        if b then
                            b.panel_x, b.panel_y = xs[i], ys[i]
                            b.alliance, b.flip = me.alliance, me.flip
                            b.run_while_dimmed = true
                            b:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        end
                    end
                    s.stage = 5
                    s.wait = 150
                end
            else
                s.wait -= 1
                if s.wait == 0 then
                    h.abort_navi(me)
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
-- 13. MetalMan (V1-V5, 0x10B..0x10F): A6BE Actor 0x1C (`0x080BE2C0`)
--     + Spinning Back-Gear `Fx 0x11` (`0x080EEFDC`).
--     3t beam -> 30t interactive `A` (held) + D-pad (newly pressed) aiming across
--     full `1..6 x 1..3` grid starting at `(user.panel_x, user.panel_y)` (`0x080BE3E2`),
--     highlighting `(tx, ty)` (`0x080BE3CC`) -> teleports to `(tx, ty)` (if blocked by
--     enemy/obstacle `0x080BE77E`, warps there `10t` then warps back to home!) ->
--     `40t` windup (`anim 3`, SFX `0xB4`) -> `6t` swing (`anim 4`) -> smashes `(x + dir, y)`
--     with `h.THROWN_PIERCING_BREAK` (`0x1A190901`), `sparks.heavy` (`0x09`), `hit_mod = 3`,
--     `field.break_panel` + `14-10` `GROUND_CRACK_FX` + `0x7E` + `shake_camera(1, 65)` ->
--     `90t` hold -> `3t` `WARP_OUT_FX` departure!
-- =============================================================================
local METAL_GEAR_KIND = new.kind {
    id = "navis/metalman-gear",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = false
            local sprite = me.sprite
            sprite:load(h.METALMAN_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 9, 0xFF
            me:set_lifecycle("update")
        elseif l == "update" then
            local parent = me.related1
            if battle.over() or not parent or not parent.active then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local show = parent.visible and parent.anim ~= 3 and parent.anim ~= 4
            me.visible = show
            if show then
                local p = parent.pos
                me.pos = Vec3.new(p.x, int.i32(p.y - 0x01_0000), int.i32(p.z - 0x01_0000))
                me:update_sprite_while_dimmed()
            end
        else
            me:destroy()
        end
    end,
}

type MetalState = {
    tx: number,
    ty: number,
    home_x: number,
    home_y: number,
    stage: number, -- 0=aim(30t), 1=warp_valid(2t), 2=warp_blocked(2t), 3=blocked_wait(10t), 4=warp_back(2t), 5=windup(40t), 6=swing(6t), 7=hold(90t)
    timer: number,
}

local METAL_OBSTACLE_CLEAR_TARGET = collision.hits_obstacles

local function metal_start_windup(me: Object, s: MetalState)
    battle.play_sound(h.DASH_SOUND)
    h.set_navi_anim(me, 3)
    s.stage = 5
    s.timer = 40
    h.dim_hitbox(me, {
        panel_x = me.panel_x,
        panel_y = me.panel_y,
        element = 0,
        z = 0,
        region = regions.single,
        hit_effect = nil,
        target = METAL_OBSTACLE_CLEAR_TARGET,
        self_type = collision.both_sides_break,
        damage = 0,
        stamina = 0,
        hit_mod = 0,
    })
end

local METALMAN_KIND = new.kind {
    id = "navis/metalman-controller",
    pool = "effect",
    state = { tx = "u8", ty = "u8", home_x = "u8", home_y = "u8", stage = "u8", timer = "u8" },
    update = h.navi_phases {
        name = "MetalMan",
        appear = h.appear_metalman(),
        effect = function(me: Object)
            local s = me.state :: MetalState
            if me.phase_init == 0 then
                h.begin_navi(me, h.METALMAN_SPRITE, 0, false, true)
                local gear = battle.spawn(METAL_GEAR_KIND)
                if gear then
                    gear.alliance = me.alliance
                    gear.related1 = me
                    gear.run_while_dimmed = true
                end
                s.home_x, s.home_y = me.panel_x, me.panel_y
                s.tx, s.ty = me.panel_x, me.panel_y
                s.stage = 0
                s.timer = 30
                me.phase_init = 4
            end

            if s.stage == 0 then
                field.highlight(s.tx, s.ty)
                s.timer -= 1
                if s.timer > 0 then
                    local owner = battle.player(me.alliance)
                    if owner and owner:dimmed_held("a") then
                        if owner:dimmed_pressed("up") and s.ty > 1 then
                            s.ty -= 1
                        elseif owner:dimmed_pressed("down") and s.ty < 3 then
                            s.ty += 1
                        elseif owner:dimmed_pressed("left") and s.tx > 1 then
                            s.tx -= 1
                        elseif owner:dimmed_pressed("right") and s.tx < 6 then
                            s.tx += 1
                        end
                    end
                else
                    local valid_dest = field.check(s.tx, s.ty, 0, h.ENEMY_OR_OBJECT_MASK[me.alliance])
                    if valid_dest then
                        if s.tx == s.home_x and s.ty == s.home_y then
                            metal_start_windup(me, s)
                        else
                            local cx, cy = field.center(s.tx, s.ty)
                            h.dim_effect(Vec3.new(cx, cy, 0x20_0000), h.WARP_IN_FX)
                            s.stage = 1
                            s.timer = 2
                        end
                    else
                        local cx, cy = field.center(s.tx, s.ty)
                        h.dim_effect(Vec3.new(cx, cy, 0x20_0000), h.WARP_IN_FX)
                        s.stage = 2
                        s.timer = 2
                    end
                end
            elseif s.stage == 1 then
                s.timer -= 1
                if s.timer == 0 then
                    h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x20_0000), h.GUTS_WARP_FX)
                    h.move_navi(me, s.tx, s.ty)
                    metal_start_windup(me, s)
                end
            elseif s.stage == 2 then
                s.timer -= 1
                if s.timer == 0 then
                    h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x20_0000), h.GUTS_WARP_FX)
                    h.move_navi(me, s.tx, s.ty)
                    s.stage = 3
                    s.timer = 10
                end
            elseif s.stage == 3 then
                s.timer -= 1
                if s.timer == 0 then
                    local cx, cy = field.center(s.home_x, s.home_y)
                    h.dim_effect(Vec3.new(cx, cy, 0x20_0000), h.WARP_IN_FX)
                    s.stage = 4
                    s.timer = 2
                end
            elseif s.stage == 4 then
                s.timer -= 1
                if s.timer == 0 then
                    h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x20_0000), h.GUTS_WARP_FX)
                    h.move_navi(me, s.home_x, s.home_y)
                    metal_start_windup(me, s)
                end
            elseif s.stage == 5 then
                s.timer -= 1
                if s.timer == 0 then
                    h.set_navi_anim(me, 4)
                    s.stage = 6
                    s.timer = 6
                end
            elseif s.stage == 6 then
                s.timer -= 1
                if s.timer == 0 then
                    local sx = me.panel_x + me.facing
                    local sy = me.panel_y
                    if field.valid(sx, sy) then
                        -- ROM 0x080BE578: `0x1A190901` -> `h.THROWN_PIERCING_BREAK`, `sparks.heavy` (`0x09`), `hit_mod = 3`!
                        h.dim_hitbox(me, {
                            panel_x = sx,
                            panel_y = sy,
                            element = 0,
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.heavy,
                            target = collision.hits_navis,
                            self_type = collision.thrown_break,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        if field.solid(sx, sy) then
                            field.break_panel(sx, sy)
                            battle.shake_camera(1, 65)
                            h.dim_effect(
                                Vec3.new(int.i32(me.pos.x + 0x28_0000 * me.facing), me.pos.y, me.pos.z),
                                h.GROUND_CRACK_FX
                            )
                            battle.play_sound(h.CRACK_SHOT_SOUND)
                            -- ROM 0x080BE5A8: 0-dmg enemy-area breaking shockwave on solid smash!
                            h.dim_hitbox(me, {
                                panel_x = sx,
                                panel_y = sy,
                                element = 0,
                                z = 0,
                                region = regions.other_area[me.alliance],
                                hit_effect = nil,
                                target = collision.hits_navis,
                                self_type = collision.breaking,
                                damage = 0,
                                stamina = 0,
                                hit_mod = 0,
                            })
                        end
                    end
                    s.stage = 7
                    s.timer = 90
                end
            else
                s.timer -= 1
                if s.timer == 0 then
                    h.end_navi(me)
                    return
                end
            end

            me:update_sprite_while_dimmed()
        end,
        leave = h.leave_beam(nil, 3),
    },
}

-- =============================================================================
-- 14. KingMan (V1-V5, 0x115..0x119): A6BE Actor 0x41 (`0x080C8304`) -> Atk 0x70 (`0x080E4C20`).
--     Sky-drops from `z = 140px` (`08-0c` `with_sprite`, `4t` hold + `-0xAAAA` gravity;
--     aborts with `14-09` `anim 2` if user panel is hole!), settles `4t`, poses `30t` in
--     `anim 3` (no highlight during windup), then leaps fixed 3 panels ahead `(x+3*dir, y)`
--     over `37t` (`vz0 = +0x07_0000`, `gz = -0x00_6000`, `4f`-blink highlight during leap).
--     FIZZLES in `14-09` `anim 4` if landing panel is OOB, hole, or occupied (`0x080C84E8`)!
--     On valid landing: SFX `0x7E` + `shake_camera(1, 10)` + sparkless center hitbox
--     (`h.THROWN_PIERCING_BREAK` `0x1A19FE01`, `hit_effect = nil`, `hit_mod = 3`) + 4 solid-only
--     CheckMate waves (`10-3e` `with_sprite`, `20t`, SFX `0xB2`, `collision.piercing`, `sparks.aqua`)!
-- =============================================================================
type KingWaveState = { timer: number }

local KINGMAN_WAVE_KIND = new.kind {
    id = "navis/kingman-wave",
    pool = "attack",
    state = { timer = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.KINGMAN_WAVE_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            battle.play_sound(h.CHECKMATE_SOUND)
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            local c = me.collision
            c.hits_while_dimmed = true
            c.element = 0
            c.hit_effect = sparks.aqua
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:set_region(regions.single)
            c:present()
            ;(me.state :: KingWaveState).timer = 20
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: KingWaveState
            s.timer -= 1
            if s.timer == 0 then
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

type KingState = {
    phase: number, -- 0=drop, 1=land_settle(4t), 2=windup(30t), 3=leap(37t), 4=post_hold(30t)
    timer: number,
    vx: number,
    vz: number,
    dest_px: number,
    dest_py: number,
}

local KINGMAN_KIND = new.kind {
    id = "navis/kingman-controller",
    pool = "effect",
    state = {
        phase = "u8",
        timer = "u8",
        vx = "i32",
        vz = "i32",
        dest_px = "i8",
        dest_py = "i8",
    },
    update = h.navi_phases {
        name = "KingMan",
        effect = function(me: Object)
            local s = me.state :: KingState
            if me.phase_init == 0 then
                -- ROM 0x080C833A: `with_sprite` (`shadow_on = false`), `z = 0x8C_0000` (`140px`)!
                h.begin_navi(me, h.KINGMAN_SPRITE, 0, false, false, true, 0x8C_0000)
                s.phase = 0
                s.timer = 4
                s.vx = 0
                s.vz = 0
                s.dest_px = me.panel_x + me.facing * 3
                s.dest_py = me.panel_y
                me.phase_init = 4
            end

            if s.phase == 0 then
                if s.timer > 0 then
                    s.timer -= 1
                else
                    s.vz = int.i32(s.vz - 0x00_AAAA)
                    local nz = int.i32(me.pos.z + s.vz)
                    if nz <= 0 then
                        if not h.user_panel_solid(me) then
                            me.visible = false
                            h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x20_0000), h.GUTS_WARP_FX)
                            h.abort_navi(me)
                            return
                        end
                        me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                        battle.play_sound(h.CRACK_SHOT_SOUND)
                        battle.shake_camera(0, 10)
                        s.phase = 1
                        s.timer = 4
                    else
                        me.pos = Vec3.new(me.pos.x, me.pos.y, nz)
                    end
                end
            elseif s.phase == 1 then
                s.timer -= 1
                if s.timer == 0 then
                    h.set_navi_anim(me, 3)
                    s.phase = 2
                    s.timer = 30
                end
            elseif s.phase == 2 then
                s.timer -= 1
                if s.timer == 0 then
                    -- ROM 0x08001082: `vz0 = +0x07_0000`, `gz = -0x00_6000` -> `dur = 37` ticks!
                    local c1x, _ = field.center(1, s.dest_py)
                    local c2x, _ = field.center(2, s.dest_py)
                    local step_x = c2x - c1x
                    local end_x = int.i32(c1x + (s.dest_px - 1) * step_x)
                    s.vx = int.i32((end_x - me.pos.x) // 37)
                    s.vz = 0x07_0000
                    s.phase = 3
                    s.timer = 37
                end
            elseif s.phase == 3 then
                local nx = int.i32(me.pos.x + s.vx)
                local nz = math.max(0, int.i32(me.pos.z + s.vz))
                s.vz = int.i32(s.vz - 0x00_6000)
                me.pos = Vec3.new(nx, me.pos.y, nz)
                local dx, dy = s.dest_px, s.dest_py
                if field.valid(dx, dy) and bit32.band(bit32.rshift(s.timer, 2), 1) ~= 0 then
                    field.highlight(dx, dy)
                end
                s.timer -= 1
                if s.timer == 0 then
                    -- ROM 0x080C84E8: landing requires in-bounds, solid, AND unoccupied!
                    if field.valid(dx, dy) and field.check(dx, dy, h.SOLID_PANEL, h.OCCUPIED_PANEL) then
                        h.move_navi(me, dx, dy, 0)
                        battle.play_sound(h.CRACK_SHOT_SOUND)
                        battle.shake_camera(0, 10)
                        -- ROM 0x080C865A: `0x1A19FE01` -> `h.THROWN_PIERCING_BREAK`, `hit_effect = nil` (`0xFE`), `hit_mod = 3`!
                        h.dim_hitbox(me, {
                            panel_x = dx,
                            panel_y = dy,
                            element = 0,
                            z = 0,
                            region = regions.single,
                            hit_effect = nil,
                            target = collision.hits_navis,
                            self_type = collision.thrown_break,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        for _, off in { { -1, 0 }, { 1, 0 }, { 0, -1 }, { 0, 1 } } do
                            local wx, wy = dx + off[1], dy + off[2]
                            if field.valid(wx, wy) and field.solid(wx, wy) then
                                local w = battle.spawn(KINGMAN_WAVE_KIND)
                                if w then
                                    w.panel_x, w.panel_y = wx, wy
                                    w.alliance, w.flip = me.alliance, me.flip
                                    w.run_while_dimmed = true
                                    w:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                                end
                            end
                        end
                        s.phase = 4
                        s.timer = 30
                    else
                        me.visible = false
                        h.dim_effect(Vec3.new(nx, me.pos.y, int.i32(nz + 0x10_0000)), h.CLAW_OUT_FX)
                        h.abort_navi(me)
                        return
                    end
                end
            else
                s.timer -= 1
                if s.timer == 0 then
                    h.end_navi(me)
                    return
                end
            end

            if me.visible then
                me:update_sprite_while_dimmed()
            end
        end,
        leave = h.leave_alpha(31, 0),
    },
}

-- =============================================================================
-- 15. DarkMan (V1-V5, 0x124..0x128): A6BE Actor 0x5B (`0x080D1D44`)
--     + Bat Swarm `0x99` (`0x080EA5B8`) + Bat `0x9A` (`0x080EA75C`)
--     + DarkHole `0x6C` (`0x080E3800`).
--     Aborts to `LEAVE` on user hole (`0x080D1E3E`). Waits `61t` in `anim 0`, then spawns
--     a DIMMED bat swarm (`16/18/20/22/24` 1-HP downward-flying bats `08-0f` `anim 6`
--     `with_sprite` from `row 0` across enemy-owned columns `4..6` / `1..3`, never repeating
--     the same column consecutively when `>=2` cols exist, every `12f`, `vy = 0x01_9999`,
--     `collision.piercing`, `hit_mod = 3`), waits until all bats have spawned, and on
--     `LEAVE` fade-out replaces any allied obstacle (`obstacle.clear_side`) with a 1-HP
--     `DarkHole` (`10-42`, `300t` closed -> `100t` open refreshing `api.set_dark_hole` live)!
-- =============================================================================
type DarkBatState = { sfx_cd: number, max_y: number }

local DARK_BAT_KIND = new.kind {
    id = "navis/darkman-bat",
    pool = "attack",
    state = { sfx_cd = "u8", max_y = "i32" },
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
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 6, 0xFF
            local cx, r1_y = field.center(me.panel_x, 1)
            local _, r3_y = field.center(me.panel_x, 3)
            -- ROM 0x080EA6B6: spawns at `(col, row 0)` (`24px` above row 1)!
            me.pos = Vec3.new(cx, int.i32(r1_y - 0x18_0000), 0)
            me.hp, me.max_hp = 1, 1
            local s = me.state :: DarkBatState
            s.sfx_cd = 1
            s.max_y = int.i32(r3_y + 0x18_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM 0x080EA7D6: `row 0x31` (destructible 1-HP projectile, non-piercing `attack_object`), `hit_mod = 3`, no hit spark!
            me:setup_collision(collision.attack_object, collision.hit_by_other_side, 3)
            me.collision.hits_while_dimmed = true
            me.collision:set_hit_effect(nil)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() or c.hit_flags ~= 0 then
                if c.hit_flags ~= 0 then
                    h.dim_effect(me.pos, h.GUTS_WARP_FX)
                end
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: DarkBatState
            s.sfx_cd -= 1
            if s.sfx_cd == 0 then
                s.sfx_cd = 32
                battle.play_sound(h.DARK_BAT_SOUND)
            end
            local p = me.pos
            local ny = int.i32(p.y + 0x01_9999)
            me.pos = Vec3.new(p.x, ny, 0)
            if ny >= s.max_y then
                h.dim_effect(me.pos, h.CLAW_OUT_FX)
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local px, py = field.panel_at(p.x, ny, me.alliance)
            if field.valid(px, py) then
                me.panel_x, me.panel_y = px, py
                c.panel_x, c.panel_y = px, py
                c:set_region(regions.single)
            else
                c:set_region(nil)
            end
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type DarkCtrlState = { count: number, swarm_done: boolean }

type DarkPortalState = { stage: number, timer: number }

-- ROM Eff 0x29: bat-hole portal (`08-0f`, `anim 3` 12t -> `anim 4` idle -> `anim 5` 6t on swarm end, `flip = 0`).
local DARK_PORTAL_KIND = new.kind {
    id = "navis/darkman-portal",
    pool = "effect",
    state = { stage = "u8", timer = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.DARKMAN_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 3, 0xFF
            local s = me.state :: DarkPortalState
            s.stage = 0
            s.timer = 12
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: DarkPortalState
            if s.stage == 0 then
                s.timer -= 1
                if s.timer == 0 then
                    me.anim, me.anim_loaded = 4, 0xFF
                    s.stage = 1
                end
            elseif s.stage == 1 then
                local swarm = me.related1
                if not (swarm and swarm.active) then
                    me.anim, me.anim_loaded = 5, 0xFF
                    s.stage = 2
                    s.timer = 6
                end
            else
                s.timer -= 1
                if s.timer == 0 then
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

type DarkSwarmState = {
    remaining: number,
    cd: number,
    num_cols: number,
    last_idx: number,
    cols: { number },
}

local DARK_SWARM_KIND = new.kind {
    id = "navis/darkman-swarm",
    pool = "attack",
    state = {
        remaining = "u8",
        cd = "u8",
        num_cols = "u8",
        last_idx = "u8",
        cols = "u8[3]",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local ctrl = me.related1
            if battle.over() then
                if ctrl and ctrl.active then
                    (ctrl.state :: DarkCtrlState).swarm_done = true
                end
                me:free()
                return
            end
            local s = me.state :: DarkSwarmState
            -- ROM 0x080EA6CA: check opponent's 3 columns (`4..6` on Side 0, `1..3` on Side 1) across all 3 rows!
            local opp_side = bit32.bxor(me.alliance, 1)
            local start_col = if me.alliance == 0 then 4 else 1
            s.num_cols = 0
            for dx = 0, 2 do
                local col = start_col + dx
                local valid_col = false
                for row = 1, 3 do
                    local p = field.panel(col, row)
                    if p and p.alliance == opp_side then
                        valid_col = true
                        break
                    end
                end
                if valid_col then
                    s.num_cols += 1
                    s.cols[s.num_cols] = col
                end
            end
            if s.num_cols == 0 then
                if ctrl and ctrl.active then
                    (ctrl.state :: DarkCtrlState).swarm_done = true
                end
                me:free()
                return
            end
            for i = 1, s.num_cols do
                local col = s.cols[i]
                local cx, r1_y = field.center(col, 1)
                local portal = battle.spawn(DARK_PORTAL_KIND, Vec3.new(cx, int.i32(r1_y - 0x18_0000), 0))
                if portal then
                    portal.alliance = me.alliance
                    portal.related1 = me
                    portal.run_while_dimmed = true
                end
            end
            s.last_idx = battle.rng_positive() % s.num_cols
            s.cd = 12
            battle.play_sound(h.FADE_SOUND)
            me:set_lifecycle("update")
        elseif l == "update" then
            local ctrl = me.related1
            if battle.over() then
                if ctrl and ctrl.active then
                    (ctrl.state :: DarkCtrlState).swarm_done = true
                end
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: DarkSwarmState
            s.cd -= 1
            if s.cd == 0 then
                s.cd = 12
                if s.remaining == 0 then
                    if ctrl and ctrl.active then
                        (ctrl.state :: DarkCtrlState).swarm_done = true
                    end
                    me:set_lifecycle("destroy")
                    return
                end
                s.remaining -= 1
                -- ROM 0x080EA678: advance `last_idx` by `1..(num_cols - 1)` so consecutive bats never share a column!
                local step = if s.num_cols > 1 then ((battle.rng_positive() % (s.num_cols - 1)) + 1) else 1
                s.last_idx = (s.last_idx + step) % s.num_cols
                local col = s.cols[s.last_idx + 1]
                local bat = battle.spawn(DARK_BAT_KIND)
                if bat then
                    bat.panel_x, bat.panel_y = col, 1
                    bat.alliance, bat.flip = me.alliance, me.flip
                    bat.run_while_dimmed = true
                    bat:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                end
            end
        else
            me:destroy()
        end
    end,
}

-- 1-HP DarkHole spawned by DarkMan on fade-out (`10-42`, 23t open -> `300t` closed -> `100t` open -> 18t close).
type NaviDarkHoleState = { phase: number, ticks: number }

local function navi_darkhole_destroy(me: Object)
    api.set_dark_hole(me.alliance, 0)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    me.visible = false
    me:set_lifecycle("destroy")
end

local NAVI_DARKHOLE_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        me.collision:set_region(nil)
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
        if battle.over() then
            me:set_action(2)
            return
        end
        local s = me.state :: NaviDarkHoleState
        if s.phase == 0 then
            -- Opening (`anim 0`, 23t): check solid/unoccupied AFTER opening completes!
            s.ticks -= 1
            if s.ticks <= 0 then
                if not field.check(me.panel_x, me.panel_y, h.SOLID_PANEL, h.OCCUPIED_PANEL) then
                    me:set_action(2)
                    return
                end
                s.phase = 1
                s.ticks = 300
            end
        elseif s.phase == 1 then
            if not field.solid(me.panel_x, me.panel_y) then
                me:set_action(2)
                return
            end
            s.ticks -= 1
            if s.ticks <= 0 then
                s.phase = 2
                s.ticks = 100
                me.anim, me.anim_loaded = 1, 0xFF
                api.set_dark_hole(me.alliance, 2)
                battle.play_sound(h.DARK_HOLE_SOUND)
            end
        elseif s.phase == 2 then
            if not field.solid(me.panel_x, me.panel_y) then
                me:set_action(2)
                return
            end
            -- ROM 0x080E3918: refreshes DarkHole aura every tick while open; stops immediately if evicted/broken!
            api.set_dark_hole(me.alliance, 2)
            s.ticks -= 1
            if s.ticks <= 0 then
                api.set_dark_hole(me.alliance, 0)
                me.anim, me.anim_loaded = 2, 0xFF
                s.phase = 3
                s.ticks = 18
            end
        else
            s.ticks -= 1
            if s.ticks <= 0 then
                me:set_action(2)
            end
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
            sprite.shadow = "ground"
            sprite.under_objects = true
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 1, 1
            me.timer = 600
            local s = me.state :: NaviDarkHoleState
            s.phase = 0
            s.ticks = 23
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.nothing, collision.nothing, 0)
            me.collision:set_region(nil)
            me.collision:present()
            battle.play_sound(h.FADE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me, "ignored")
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

local DARKMAN_KIND = new.kind {
    id = "navis/darkman-controller",
    pool = "effect",
    state = { count = "u8", swarm_done = "bool" },
    update = h.navi_phases {
        name = "DarkMan",
        appear = h.appear_alpha(h.DARKMAN_SPRITE, false),
        effect = function(me: Object)
            local s = me.state :: DarkCtrlState
            if me.phase_init == 0 then
                if not h.user_panel_solid(me) then
                    h.end_navi(me)
                    return
                end
                me.timer = 0
                s.swarm_done = false
                me.phase_init = 4
            end
            local t = me.timer
            if t < 61 then
                me.timer = t + 1
            elseif t == 61 then
                me.timer = 62
                local sw = battle.spawn(DARK_SWARM_KIND)
                if sw then
                    sw.panel_x, sw.panel_y = me.panel_x, me.panel_y
                    sw.alliance, sw.flip = me.alliance, me.flip
                    sw.related1 = me
                    sw.run_while_dimmed = true
                    sw:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    ;(sw.state :: DarkSwarmState).remaining = s.count
                else
                    s.swarm_done = true
                end
            elseif s.swarm_done then
                h.end_navi(me)
                return
            end
            me:update_sprite_while_dimmed()
        end,
        -- ROM 0x080D1F18..0x080D1F44: clear existing owner obstacle (`0x080B5712`) & spawn DarkHole 1 panel ahead!
        leave = h.leave_alpha(31, 0, function(me: Object)
            for _, o in field.objects(me.alliance) do
                obstacle.remove(o)
            end
            local hx = me.panel_x + me.facing
            if field.valid(hx, me.panel_y) then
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
        local o = h.spawn_controller(DARKMAN_KIND, user, spec)
        if o then
            (o.state :: DarkCtrlState).count = bats
        end
        return o
    end
end

-- =============================================================================
-- 16. JapanMan (V1-V5, 0x129..0x12D): A6BE Actor 0x61 (`0x080D391C..0x080D3CE6`).
--     Stays on USER's panel (`with_sprite`, aborts to `LEAVE` if hole!).
--     3-thrust base flurry (`48t`, every `16t`, `regions.wide` at `(x+2*dir, y)`,
--     `collision.piercing_slash` `0x2B`, `sparks.heavy` `0x09`, `hit_mod = 1`, SFX `0x132`);
--     alternating `A`/`B` mashing (`0x080D3C4E`) extends flurry in 2 stages (`>=6` -> `+1`,
--     `>=8` -> `+2`, then `>=3` during bonus -> `+1`, up to `6` flurry hits total!),
--     followed by `20t` `anim 0` pause -> `12t` 3-tile forward finisher (`x+1..3*dir`
--     every `4t`, `collision.piercing_slash`, `sparks.heavy` `0x09`, `hit_mod = 3`, SFX `0x131`)
--     -> `30t` `anim 0` post-wait -> `LEAVE`!
-- =============================================================================
type JapanState = {
    stage: number, -- 0=wait(31t), 1=base(48t), 2=bonus1(16/32t), 3=bonus2(16t), 4=pause(20t), 5=finisher(12t), 6=post(30t)
    timer: number,
    step_cd: number,
    mash_count: number,
    expect_b: boolean,
    fin_step: number,
}

type JapanFinHitState = { ticks: number }

local JAPAN_FINISHER_HIT_KIND = new.kind {
    id = "navis/japanman-finisher-hit",
    pool = "attack",
    state = { ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x16_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.slash, collision.hits_navis, 3)
            local c = me.collision
            c.hits_while_dimmed = true
            c.element = 0
            c:set_hit_effect(sparks.heavy)
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:set_region(regions.single)
            c:present()
            ;(me.state :: JapanFinHitState).ticks = 5
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            local s = me.state :: JapanFinHitState
            s.ticks -= 1
            if battle.over() or c.hit_flags ~= 0 or s.ticks == 0 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c:present()
        else
            me:destroy()
        end
    end,
}

local function poll_japan_mash(me: Object, s: JapanState)
    local owner = battle.player(me.alliance)
    if not owner then
        return
    end
    if not s.expect_b and owner:dimmed_held("a") then
        s.expect_b = true
        s.mash_count += 1
    elseif s.expect_b and owner:dimmed_held("b") then
        s.expect_b = false
        s.mash_count += 1
    end
end

local function tick_japan_flurry(me: Object, s: JapanState): boolean
    s.timer -= 1
    if s.timer == 0 then
        return false
    end
    s.step_cd -= 1
    if s.step_cd == 0 then
        s.step_cd = 16
        battle.play_sound(h.SPEAR_FLURRY_SOUND)
        local fx = me.panel_x + me.facing * 2
        if field.valid(fx, me.panel_y) then
            -- ROM 0x080D3CA6: `0x2B2C0904` -> `regions.wide`, `sparks.heavy` (`0x09`), `collision.piercing_slash`, `hit_mod = 1`!
            h.dim_hitbox(me, {
                panel_x = fx,
                panel_y = me.panel_y,
                element = 0,
                z = 0x16_0000,
                region = regions.wide,
                hit_effect = sparks.heavy,
                target = collision.hits_navis,
                self_type = collision.slash,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 1,
            })
        end
    end
    return true
end

local JAPANMAN_KIND = new.kind {
    id = "navis/japanman-controller",
    pool = "effect",
    state = {
        stage = "u8",
        timer = "u8",
        step_cd = "u8",
        mash_count = "u8",
        expect_b = "bool",
        fin_step = "u8",
    },
    update = h.navi_phases {
        name = "JapanMan",
        appear = h.appear_alpha(h.JAPANMAN_SPRITE, false, function(me: Object, t: number)
            if t == 0 then
                h.spawn_synced_overlay(me, h.JAPANMAN_SPRITE, 7, { flip = bit32.bxor(me.alliance, 1) })
            end
        end),
        effect = function(me: Object)
            local s = me.state :: JapanState
            if me.phase_init == 0 then
                if not h.user_panel_solid(me) then
                    h.end_navi(me)
                    return
                end
                s.stage = 0
                s.timer = 30
                s.step_cd = 1
                s.mash_count = 0
                s.expect_b = false
                s.fin_step = 0
                me.phase_init = 4
            end
            if s.stage == 0 then
                if s.timer > 0 then
                    s.timer -= 1
                else
                    h.set_navi_anim(me, 6)
                    s.stage = 1
                    s.timer = 48
                    s.step_cd = 1
                end
            elseif s.stage == 1 then
                poll_japan_mash(me, s)
                if not tick_japan_flurry(me, s) then
                    if s.mash_count >= 8 then
                        s.timer = 32
                        s.step_cd = 1
                        s.mash_count = 0
                        s.stage = 2
                    elseif s.mash_count >= 6 then
                        s.timer = 16
                        s.step_cd = 1
                        s.mash_count = 0
                        s.stage = 2
                    else
                        h.set_navi_anim(me, 0)
                        s.timer = 20
                        s.stage = 4
                    end
                end
            elseif s.stage == 2 then
                poll_japan_mash(me, s)
                if not tick_japan_flurry(me, s) then
                    if s.mash_count >= 3 then
                        s.timer = 16
                        s.step_cd = 1
                        s.mash_count = 0
                        s.stage = 3
                    else
                        h.set_navi_anim(me, 0)
                        s.timer = 20
                        s.stage = 4
                    end
                end
            elseif s.stage == 3 then
                if not tick_japan_flurry(me, s) then
                    h.set_navi_anim(me, 0)
                    s.timer = 20
                    s.stage = 4
                end
            elseif s.stage == 4 then
                s.timer -= 1
                if s.timer == 0 then
                    h.set_navi_anim(me, 5)
                    battle.play_sound(h.SPEAR_FINISH_SOUND)
                    s.timer = 12
                    s.step_cd = 1
                    s.fin_step = 0
                    s.stage = 5
                end
            elseif s.stage == 5 then
                -- ROM 0x080D3B48..0x080D3B98: 3 sequential forward tiles every 4t (`0x2B2C0901`, `hit_mod = 3`)!
                s.timer -= 1
                if s.timer == 0 then
                    h.set_navi_anim(me, 0)
                    s.timer = 30
                    s.stage = 6
                else
                    s.step_cd -= 1
                    if s.step_cd == 0 then
                        s.step_cd = 4
                        s.fin_step += 1
                        if s.fin_step <= 3 then
                            local fx = me.panel_x + me.facing * s.fin_step
                            if field.valid(fx, me.panel_y) then
                                local fh = battle.spawn(JAPAN_FINISHER_HIT_KIND)
                                if fh then
                                    fh.panel_x, fh.panel_y = fx, me.panel_y
                                    fh.alliance, fh.flip = me.alliance, me.flip
                                    fh.run_while_dimmed = true
                                    fh:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                                end
                            end
                        end
                    end
                end
            else
                s.timer -= 1
                if s.timer == 0 then
                    h.end_navi(me)
                    return
                end
            end
            me:update_sprite_while_dimmed()
        end,
        leave = h.leave_alpha(31, 0),
    },
}

-- =============================================================================
-- 17. Punk (0x110): A3XE `bn3b` Actor 0x45 (`0x080C9C68`)
--     + Atk `0x74` (`0x080E566C`, `10-40` Giant Ball) + Atk `0x77` (`0x080E5EE4`, `10-43` Rollers).
--     Aborts to `LEAVE` (`leave_alpha(31, 0)`) on user hole! Polls command inputs across `38t`
--     `appear_alpha` (`with_sprite`, `bonus = dmg - 180`):
--       1. `B + Back` (`0x080CA590`): `24t` `anim 3` (`0xBD`) -> `10-40` Giant Ball (`with_sprite`,
--          `400 + b`, `collision.piercing`, `sparks.heavy` `0x09`, `hit_mod = 0`, `statuses.confuse`)
--       2. `Down -> Forward -> Down -> Forward` / `Down + Forward` (`0x080CA5C2`): Dual `10-43`
--          Rollers (`ground` shadow, `100 + b` on rows 1 & 3, `0x133`) + warp & 2x `regions.wide`
--          Slash (`200 + b`, `collision.piercing`, `sparks.heavy`, `0x7F` + `0c-0d` `BIG_SLASH_FX`)
--       3. `HP <= MaxHP // 4` (`0x080C9DB4`): Continuous Sine-Wave Roll (`4 px/t`, `0x814A`
--          afterimages, `360 + b`, `collision.thrown_piercing`, `sparks.heavy`, `0x133`, stops on hole)
--       4. Default (`0x080C9DF4`): Continuous `8 px/t` Perimeter Loop Roll (`0x814A` afterimages,
--          `180 + b`, `collision.thrown_piercing`, `sparks.heavy`, `0x133`, stops on hole)
-- =============================================================================
local PUNK_ALL_OBSTACLE_MASK = 0x30800000
local PUNK_SLASH_FX = new.effect { sprite = asset.sprite("punk-slash"), anim = 0, palette = 0, steps = 6 }

-- Quarter-wave sine lookup (`0..64` -> `0..255`) matching `bn3b` `0x0800560C`.
local PUNK_SINE_Q: { number } = {
    0, 6, 12, 18, 25, 31, 37, 43, 49, 56, 62, 68, 74, 80, 86, 92,
    97, 103, 109, 115, 120, 126, 131, 136, 142, 147, 152, 157, 162, 167, 171, 176,
    180, 185, 189, 193, 197, 201, 205, 208, 212, 215, 219, 222, 225, 228, 231, 233,
    236, 238, 240, 242, 244, 246, 247, 249, 250, 251, 252, 253, 254, 255, 255, 255,
    255,
}

local function punk_sin256(idx256: number): number
    local i = bit32.band(idx256, 0xFF)
    if i < 64 then
        return PUNK_SINE_Q[i + 1]
    elseif i < 128 then
        return PUNK_SINE_Q[129 - i]
    elseif i < 192 then
        return -PUNK_SINE_Q[i - 127]
    else
        return -PUNK_SINE_Q[257 - i]
    end
end

type PunkBallState = { sub: number, timer: number, last_col: number }

local PUNK_BALL_KIND = new.kind {
    id = "navis/punk-ball",
    pool = "attack",
    state = { sub = "u8", timer = "u8", last_col = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or me.panel_y < 1 or me.panel_y > 3 then
                me:free()
                return
            end
            local dir = if me.alliance == 0 then 1 else -1
            me.panel_x = 5 - 3 * me.alliance
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.PUNK_BIG_BALL_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(int.i32(me.pos.x + 0x08_0000 * dir), me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.piercing, collision.hits_navis, 0)
            local c = me.collision
            c.hits_while_dimmed = true
            c.element = 0
            c.hit_effect = sparks.heavy
            c.status_base = statuses.confuse
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:set_region(nil)
            c:present()
            local s = me.state :: PunkBallState
            s.sub = 0
            s.timer = 0
            s.last_col = 0xFF
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: PunkBallState
            local dir = if me.alliance == 0 then 1 else -1
            if s.sub == 0 then
                -- ROM 0x080E5888..0x080E58D0 (`[#0x4] = 2`: `{ 1, 7, 13, 255 }` over `30t`)!
                local step = 0
                if s.timer >= 13 then
                    step = 3
                elseif s.timer >= 7 then
                    step = 2
                elseif s.timer >= 1 then
                    step = 1
                end
                local opp_edge = 7 * bit32.bxor(me.alliance, 1)
                local col = opp_edge - step * dir
                if col >= 1 and col <= 6 then
                    field.highlight(col, me.panel_y)
                    if col ~= s.last_col then
                        s.last_col = col
                        c.panel_x, c.panel_y = col, me.panel_y
                        c:set_region(regions.single)
                    end
                else
                    c:set_region(nil)
                end
                s.timer += 1
                if s.timer >= 30 then
                    c:set_region(nil)
                    s.sub = 1
                    s.timer = 4
                end
            else
                me.pos = Vec3.new(int.i32(me.pos.x + 0x1E_0000 * dir), me.pos.y, 0)
                s.timer -= 1
                if s.timer == 0 then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type PunkRollerState = { row_idx: number, leg: number, wait: number, last_px: number, last_py: number, turn_col: number }

local PUNK_ROLLER_KIND = new.kind {
    id = "navis/punk-roller",
    pool = "attack",
    state = { row_idx = "u8", leg = "u8", wait = "u8", last_px = "u8", last_py = "u8", turn_col = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: PunkRollerState
            me.panel_x = if me.alliance == 0 then 1 else 6
            me.panel_y = if s.row_idx == 0 then 1 else 3
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.PUNK_ROLLER_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), h.CLAW_IN_FX)
            s.leg = 0
            s.wait = if s.row_idx == 0 then 50 else 30
            s.last_px, s.last_py = 0, 0
            s.turn_col = if me.alliance == 0 then 6 else 1
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            local c = me.collision
            c.hits_while_dimmed = true
            c.element = 0
            c.hit_effect = nil
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:set_region(nil)
            c:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: PunkRollerState
            if s.leg == 0 then
                s.wait -= 1
                if s.wait == 0 then
                    local dir = if me.alliance == 0 then 1 else -1
                    local back_col = if me.alliance == 0 then 1 else 6
                    local far_col = if me.alliance == 0 then 6 else 1
                    local opp_body = h.OPP_BODY_MASK[me.alliance]
                    s.turn_col = far_col
                    for col = back_col + dir, far_col, dir do
                        local has_enemy = false
                        for r = 1, 3 do
                            if bit32.btest(field.flags(col, r), opp_body) then
                                has_enemy = true
                                break
                            end
                        end
                        if has_enemy then
                            s.turn_col = col
                            break
                        end
                    end
                    s.leg = 1
                end
            else
                local dir = if me.alliance == 0 then 1 else -1
                local back_col = if me.alliance == 0 then 1 else 6
                local end_row = if s.row_idx == 0 then 3 else 1
                local vy_sign = if s.row_idx == 0 then 1 else -1
                local nx, ny = me.pos.x, me.pos.y
                if s.leg == 1 then
                    local tx, _ = field.center(s.turn_col, me.panel_y)
                    nx = int.i32(nx + 0x08_0000 * dir)
                    if (dir > 0 and nx >= tx) or (dir < 0 and nx <= tx) then
                        nx = tx
                        s.leg = 2
                    end
                elseif s.leg == 2 then
                    local _, ty = field.center(s.turn_col, end_row)
                    ny = int.i32(ny + 0x08_0000 * vy_sign)
                    if (vy_sign > 0 and ny >= ty) or (vy_sign < 0 and ny <= ty) then
                        ny = ty
                        s.leg = 3
                    end
                else
                    local tx, _ = field.center(back_col, end_row)
                    nx = int.i32(nx - 0x08_0000 * dir)
                    if (dir > 0 and nx <= tx) or (dir < 0 and nx >= tx) then
                        h.dim_effect(Vec3.new(tx, ny, 0x10_0000), h.WARP_OUT_FX)
                        c:set_region(nil)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                end
                me.pos = Vec3.new(nx, ny, 0)
                local px, py = field.panel_at(nx, ny, me.alliance)
                if not field.valid(px, py) or not field.solid(px, py) or bit32.btest(field.flags(px, py), PUNK_ALL_OBSTACLE_MASK) then
                    h.dim_effect(Vec3.new(nx, ny, 0x10_0000), h.WARP_OUT_FX)
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x, me.panel_y = px, py
                c.panel_x, c.panel_y = px, py
                if px ~= s.last_px or py ~= s.last_py then
                    s.last_px, s.last_py = px, py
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

type PunkState = {
    move_id: number, -- 1=perimeter(180), 2=sine(360), 3=giantball(400), 4=rollers+slash(100/200), 5=standalone slash(200x2)
    b_win: number,
    df_win: number,
    df_step: number,
    bonus: number,
    stage: number,
    timer: number,
    leg: number,
    home_x: number,
    home_y: number,
    last_px: number,
    last_py: number,
    trail_cd: number,
    phase: number,
    target_col: number,
    target_row: number,
}

local function poll_punk_cmd(me: Object, t: number)
    local s = me.state :: PunkState
    if t == 0 then
        s.move_id = 0
        s.b_win = 0
        s.df_win = 0
        s.df_step = 0
    end
    if s.move_id ~= 0 then
        return
    end
    local owner = battle.player(me.alliance)
    if not owner then
        return
    end
    local back_key: Key = if me.alliance == 0 then "left" else "right"
    local fwd_key: Key = if me.alliance == 0 then "right" else "left"

    -- Command 1 (`0x080CA590`): `B` then `Back` within 48t (same-frame newly-pressed fallthrough allowed).
    if s.b_win == 0 and owner:dimmed_pressed("b") then
        s.b_win = 48
    end
    if s.b_win > 0 then
        if owner:dimmed_pressed(back_key) then
            s.move_id = 3
            return
        end
        s.b_win -= 1
    end

    -- Command 2 (`0x080CA5C2`): exclusive held `Down -> Forward -> Down -> Forward` within 48t.
    if s.df_win > 0 then
        s.df_win -= 1
        if s.df_win == 0 then
            s.df_step = 0
        end
    end
    local only_down = owner:dimmed_held("down")
        and not (
            owner:dimmed_held("up")
            or owner:dimmed_held("left")
            or owner:dimmed_held("right")
            or owner:dimmed_held("a")
            or owner:dimmed_held("b")
        )
    local only_fwd = owner:dimmed_held(fwd_key)
        and not (
            owner:dimmed_held("up")
            or owner:dimmed_held("down")
            or owner:dimmed_held(back_key)
            or owner:dimmed_held("a")
            or owner:dimmed_held("b")
        )
    if (s.df_step == 0 or s.df_step == 2) and only_down then
        if s.df_step == 0 then
            s.df_win = 48
        end
        s.df_step += 1
    elseif (s.df_step == 1 or s.df_step == 3) and only_fwd then
        s.df_step += 1
        if s.df_step >= 4 then
            s.move_id = 4
        end
    end
end

local function punk_spawn_afterimage(me: Object)
    battle.afterimage(me, me.pos, {
        sprite = h.PUNK_SPRITE,
        anim = me.anim,
        flip = bit32.bxor(me.alliance, 1),
        color_shader = 0x814A,
        lifetime = 10,
        shadow = "hidden",
    })
end

local function punk_teleport_target(me: Object): number?
    -- A6BE `0x080CA388..0x080CA498`: locate opponent actor (`OPP_BODY_MASK`, NOT panel alliance!)
    -- across cols 2..6 (side 0) or 5..1 (side 1), step 1 col back, then scan backward to `back_col`
    -- along row 2 stopping immediately on non-solid panels and skipping obstacles (`0x30800000`)
    -- or enemy bodies. Never forbids opponent-owned panels so Punk can warp onto enemy territory.
    local dir = if me.alliance == 0 then 1 else -1
    local back_col = if me.alliance == 0 then 1 else 6
    local far_col = if me.alliance == 0 then 6 else 1
    local opp_body = h.OPP_BODY_MASK[me.alliance]
    local found_col: number? = nil
    for col = (if me.alliance == 0 then 2 else 5), far_col, dir do
        for r = 1, 3 do
            if bit32.btest(field.flags(col, r), opp_body) then
                found_col = col
                break
            end
        end
        if found_col ~= nil then
            break
        end
    end
    if found_col == nil then
        return nil
    end
    for col = found_col - dir, back_col, -dir do
        if not field.valid(col, 2) or not field.solid(col, 2) then
            return nil
        end
        if field.check(col, 2, h.SOLID_PANEL, 0x30800000) and not bit32.btest(field.flags(col, 2), opp_body) then
            return col
        end
    end
    return nil
end

local function punk_roll_step_hit(me: Object, s: PunkState, nx: number, ny: number, dmg: number, highlight: boolean): boolean
    local px, py = field.panel_at(nx, ny, me.alliance)
    if not field.valid(px, py) or not field.solid(px, py) then
        me.visible = false
        h.dim_effect(Vec3.new(nx, ny, 0x10_0000), h.WARP_OUT_FX)
        h.abort_navi(me)
        return false
    end
    me.panel_x, me.panel_y = px, py
    if highlight then
        field.highlight(px, py)
    end
    if px ~= s.last_px or py ~= s.last_py then
        s.last_px, s.last_py = px, py
        h.dim_hitbox(me, {
            panel_x = px,
            panel_y = py,
            element = 0,
            z = 0,
            region = regions.single,
            hit_effect = sparks.heavy,
            target = collision.hits_navis,
            self_type = collision.breaking,
            damage = dmg,
            stamina = me.stamina,
            hit_mod = 3,
        })
    end
    return true
end

local PUNK_KIND = new.kind {
    id = "navis/punk-controller",
    pool = "effect",
    state = {
        move_id = "u8",
        b_win = "u8",
        df_win = "u8",
        df_step = "u8",
        bonus = "u16",
        stage = "u8",
        timer = "u8",
        leg = "u8",
        home_x = "u8",
        home_y = "u8",
        last_px = "u8",
        last_py = "u8",
        trail_cd = "u8",
        phase = "i32",
        target_col = "u8",
        target_row = "u8",
    },
    update = h.navi_phases {
        name = "Punk",
        appear = h.appear_alpha(h.PUNK_SPRITE, false, poll_punk_cmd),
        effect = function(me: Object)
            local s = me.state :: PunkState
            if me.phase_init == 0 then
                if not h.user_panel_solid(me) then
                    h.end_navi(me)
                    return
                end
                s.bonus = if me.damage >= 180 then (me.damage - 180) else 0
                s.home_x, s.home_y = me.panel_x, me.panel_y
                s.last_px, s.last_py = me.panel_x, me.panel_y
                s.trail_cd = 0
                -- A6BE `0x080CA528` 5-move priority (competitive PvP assumes Key Item `0x39` WrstBand owned):
                --   1. WrstBand && back_center && full_charge && Cmd2 (`↓→↓→`) -> Move 4 (Dual Rollers + Teleport 2x Wide Slash)
                --   2. Cmd1 (`B -> Back`)                                      -> Move 3 (Giant Ball, 400+b)
                --   3. back_center && full_charge (no command needed)          -> Move 5 (Action 0x10: Teleport 2x Wide Slash, 200+b x 2)
                --   4. WrstBand (true in PvP) || hp <= max_hp / 4              -> Move 2 (Sine-Wave Roll, 360+b)
                --   5. Fallback (no WrstBand & hp > 25%)                       -> Move 1 (Perimeter Roll, 180+b)
                local back_col = if me.alliance == 0 then 1 else 6
                local back_center = me.panel_x == back_col and me.panel_y == 2
                local full_charge = api.state(me.alliance).chip_b_full_charge
                if s.move_id == 4 and not (back_center and full_charge) then
                    s.move_id = 0
                end
                if s.move_id == 0 then
                    if back_center and full_charge then
                        s.move_id = 5 -- Standalone Teleport + 2x Wide Slash (`200 + bonus` x 2)
                    else
                        s.move_id = 2 -- PvP WrstBand default: Sine-Wave Roll (`360 + bonus`)
                    end
                end
                if s.move_id == 3 then
                    h.set_navi_anim(me, 3)
                    battle.play_sound(h.CLAW_SOUND)
                    s.stage = 0
                    s.timer = 24
                elseif s.move_id == 4 then
                    h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), h.WARP_OUT_FX)
                    me.visible = false
                    battle.play_sound(h.PUNK_ROLL_SOUND)
                    for idx = 0, 1 do
                        local r = battle.spawn(PUNK_ROLLER_KIND)
                        if r then
                            r.alliance, r.flip = me.alliance, me.flip
                            r.run_while_dimmed = true
                            r:set_damage_word(int.u32(bit32.bor(100 + s.bonus, bit32.lshift(me.stamina, 16))))
                            ;(r.state :: PunkRollerState).row_idx = idx
                        end
                    end
                    s.stage = 0
                    s.timer = 80
                elseif s.move_id == 5 then
                    local stand_x = punk_teleport_target(me)
                    if not stand_x then
                        h.end_navi(me)
                        return
                    end
                    local dir_init = if me.alliance == 0 then 1 else -1
                    h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), h.WARP_OUT_FX)
                    s.target_col = math.clamp(stand_x + dir_init, 1, 6)
                    s.target_row = 2
                    h.move_navi(me, stand_x, 2, 0)
                    h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), h.WARP_IN_FX)
                    me.visible = true
                    h.set_navi_anim(me, 4)
                    s.stage = 1
                    s.timer = 10
                else
                    h.set_navi_anim(me, 6)
                    s.stage = 0
                    s.timer = 9
                    s.leg = 0
                    s.phase = if battle.rng_positive() % 2 == 0 then 0 else 0x80_0000
                end
                me.phase_init = 4
            end

            local dir = if me.alliance == 0 then 1 else -1
            if s.move_id == 3 then
                if s.stage == 0 then
                    s.timer -= 1
                    if s.timer == 0 then
                        local b = battle.spawn(PUNK_BALL_KIND)
                        if b then
                            b.panel_x, b.panel_y = me.panel_x, me.panel_y
                            b.alliance, b.flip = me.alliance, me.flip
                            b.run_while_dimmed = true
                            b:set_damage_word(int.u32(bit32.bor(400 + s.bonus, bit32.lshift(me.stamina, 16))))
                        end
                        s.stage = 1
                    end
                elseif s.stage == 1 then
                    local any_ball = false
                    for _, obj in battle.objects_of(PUNK_BALL_KIND) do
                        if obj.alliance == me.alliance then
                            any_ball = true
                            break
                        end
                    end
                    if not any_ball then
                        h.set_navi_anim(me, 0)
                        s.stage = 2
                        s.timer = 10
                    end
                else
                    s.timer -= 1
                    if s.timer == 0 then
                        h.end_navi(me)
                        return
                    end
                end
            elseif s.move_id == 4 or s.move_id == 5 then
                if s.stage == 0 then
                    s.timer -= 1
                    if s.timer == 0 then
                        local stand_x = punk_teleport_target(me)
                        if not stand_x then
                            h.end_navi(me)
                            return
                        end
                        s.target_col = math.clamp(stand_x + dir, 1, 6)
                        s.target_row = 2
                        h.move_navi(me, stand_x, 2, 0)
                        h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), h.WARP_IN_FX)
                        me.visible = true
                        h.set_navi_anim(me, 4)
                        s.stage = 1
                        s.timer = 10
                    end
                elseif s.stage == 1 then
                    s.timer -= 1
                    if s.timer == 0 then
                        h.set_navi_anim(me, 5)
                        s.stage = 2
                        s.timer = 23
                    end
                else
                    if s.timer == 23 or s.timer == 16 then
                        if s.timer == 23 then
                            battle.play_sound(h.MIST_STRIKE_SOUND)
                        end
                        h.dim_hitbox(me, {
                            panel_x = s.target_col,
                            panel_y = s.target_row,
                            element = 0,
                            z = 0,
                            region = regions.wide,
                            hit_effect = nil,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = 200 + s.bonus,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                    elseif s.timer == 13 then
                        h.dim_effect(
                            Vec3.new(me.pos.x, int.i32(me.pos.y - 0x01_0000), int.i32(me.pos.z - 0x01_0000)),
                            PUNK_SLASH_FX,
                            bit32.bxor(me.alliance, 1)
                        )
                    end
                    s.timer -= 1
                    if s.timer == 0 then
                        h.end_navi(me)
                        return
                    end
                end
            elseif s.move_id == 2 then
                -- Move 2: Sine-Wave Roll (`0x080C9F90..0x080CA07A`)
                if s.stage == 0 then
                    s.timer -= 1
                    if s.timer == 0 then
                        battle.play_sound(h.PUNK_ROLL_SOUND)
                        h.set_navi_anim(me, 7)
                        s.stage = 1
                    end
                else
                    s.trail_cd += 1
                    if s.trail_cd >= 4 then
                        s.trail_cd = 0
                        punk_spawn_afterimage(me)
                    end
                    local nx = int.i32(me.pos.x + 0x04_0000 * dir)
                    if math.abs(nx // 0x10000) > 155 then
                        me.visible = false
                        h.abort_navi(me)
                        return
                    end
                    s.phase = bit32.band(s.phase + 0x0C_CCCC, 0xFF_FFFF)
                    local _, row2_cy = field.center(s.home_x, 2)
                    local sin_val = punk_sin256(bit32.rshift(s.phase, 16))
                    local ny = int.i32(row2_cy + sin_val * 0x1800)
                    me.pos = Vec3.new(nx, ny, 0)
                    if not punk_roll_step_hit(me, s, nx, ny, 360 + s.bonus, true) then
                        return
                    end
                end
            else
                -- Move 1: Default Perimeter Loop Roll (`0x080C9DF4..0x080C9F8E`)
                if s.stage == 0 then
                    s.timer -= 1
                    if s.timer == 0 then
                        battle.play_sound(h.PUNK_ROLL_SOUND)
                        h.set_navi_anim(me, 7)
                        s.stage = 1
                        s.leg = if s.home_y < 3 then 0 else 1
                    end
                else
                    s.trail_cd += 1
                    if s.trail_cd >= 4 then
                        s.trail_cd = 0
                        punk_spawn_afterimage(me)
                    end
                    local nx, ny = me.pos.x, me.pos.y
                    local opp_body = h.OPP_BODY_MASK[me.alliance]
                    local far_col = if me.alliance == 0 then 6 else 1
                    if s.leg == 0 then
                        local _, row3_cy = field.center(s.home_x, 3)
                        ny = int.i32(ny + 0x08_0000)
                        if ny >= row3_cy then
                            ny = row3_cy
                            s.leg = 1
                        end
                    elseif s.leg == 1 then
                        nx = int.i32(nx + 0x08_0000 * dir)
                        local px, _ = field.panel_at(nx, ny, me.alliance)
                        if field.valid(px, 3) and px ~= s.home_x then
                            local cx, _ = field.center(px, 3)
                            if (dir > 0 and nx >= cx) or (dir < 0 and nx <= cx) then
                                local turn = (px == far_col)
                                if not turn then
                                    for r = 1, 3 do
                                        if bit32.btest(field.flags(px, r), opp_body) then
                                            turn = true
                                            break
                                        end
                                    end
                                end
                                if turn then
                                    nx = cx
                                    s.leg = 2
                                end
                            end
                        end
                    elseif s.leg == 2 then
                        local _, row1_cy = field.center(me.panel_x, 1)
                        ny = int.i32(ny - 0x08_0000)
                        if ny <= row1_cy then
                            ny = row1_cy
                            s.leg = 3
                        end
                    elseif s.leg == 3 then
                        local home_cx, _ = field.center(s.home_x, 1)
                        nx = int.i32(nx - 0x08_0000 * dir)
                        if (dir > 0 and nx <= home_cx) or (dir < 0 and nx >= home_cx) then
                            nx = home_cx
                            if s.home_y == 1 then
                                h.move_navi(me, s.home_x, s.home_y, 0)
                                h.end_navi(me)
                                return
                            end
                            s.leg = 4
                        end
                    else
                        local _, home_cy = field.center(s.home_x, s.home_y)
                        ny = int.i32(ny + 0x08_0000)
                        if ny >= home_cy then
                            h.move_navi(me, s.home_x, s.home_y, 0)
                            h.end_navi(me)
                            return
                        end
                    end
                    me.pos = Vec3.new(nx, ny, 0)
                    if not punk_roll_step_hit(me, s, nx, ny, 180 + s.bonus, false) then
                        return
                    end
                end
            end

            if me.visible then
                me:update_sprite_while_dimmed()
            end
        end,
        leave = h.leave_alpha(31, 0),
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
    japanman = h.navi_chip({ "Y" }, "null", "sword", 40, 82, 2, japanman_hook),
    japanmnv2 = h.navi_chip({ "Y" }, "null", "sword", 45, 85, 3, japanman_hook),
    japanmnv3 = h.navi_chip({ "Y" }, "null", "sword", 50, 88, 4, japanman_hook),
    japanmnv4 = h.navi_chip({ "Y" }, "null", "sword", 55, 91, 4, japanman_hook),
    japanmnv5 = h.navi_chip({ "Y" }, "null", "sword", 60, 94, 4, japanman_hook, "giga"),
}
