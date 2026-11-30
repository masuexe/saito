--!strict
-- EXE3 Magnum, Ratton, NoBeam, IceWave & Arrow chips (ROM-verified against A6BE `bn3.gba`):
--   - Magnum1-3 (0x051..0x053): Dim 49 (`0x080FC138`) -> NO aimbot!
--                               Magnum1 sweeps vertical col L->R (7t/col, `wide`);
--                               Magnum2 sweeps horizontal enemy row B->T (7t/row, `region_1d`);
--                               Magnum3 sweeps vertical col R->L (5t/col, `wide` — NOT Plus!).
--                               Press A (`dimmed_pressed("a")`) or 180t auto-fire; breaks UNOCCUPIED panels only!
--   - Ratton1-3 (0x03A..0x03C): Fam 29 (`0x080B2BE4`) -> Atk #0x23 (`10-0b` pal 0/1/2, HP=1 destructible,
--                               dies on holes, smooth 2.5/3.2/4.0 px/t, backward-col turn scan, SFX `0xB0`/`0x76`).
--   - NoBeam1-3 (0x094..0x096): Fam 58 (`0x080B4324`) -> checks ONLY `(x - dir, y)` for occupant/obstacle;
--                               **DUDS COMPLETELY (0 dmg, no beam) if empty!**
--                               Traveling `0c-36` beam, non-piercing, **`hit_mod = 0`**, **Paralyze**, SFX `0x97`!
--   - IceWave1-3 (0x05A..0x05C): Fam 38 (`0x080B3510`) -> **1 SINGLE sine-wave projectile** (`10-25`, 20/15/10t)
--                                oscillating across 2 adjacent rows, **NEVER freezes panels**, destructible 1 HP, SFX `0x10C`!
--   - Arrow1-3 (0x060..0x062):  Fam 55 (`0x080B41D8`) -> **1 SINGLE diagonal-turning arrow** (`04-1d` pal 0/2/4)
--                               from `(x+dir, y)`: straight across own area -> 15t pause -> diagonal flight, SFX `0x7D`!

local anims = require("../lib/anims")
local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local element = require("@exelib/element")
local hitbox = require("../lib/hitbox")
local math_tables = require("../rules/math")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")

local MAGNUM_TARGET_SPRITE = asset.sprite("magnum-target") -- A6BE `10-41` anim 1
local RATTON_SPRITE = asset.sprite("ratton-obj") -- A6BE `10-0b` anim 0 pal 0/1/2
local NOBEAM_SPRITE = asset.sprite("nobeam-beam") -- A6BE `0c-36` anim 0/1
local ICEWAVE_SPRITE = asset.sprite("icewave-obj") -- A6BE `10-25` anim 0
local ARROW_SPRITE = asset.sprite("arrow-obj") -- A6BE `04-1d` anim 0/1/3 pal 0/2/4
local WARP_FLASH_SPRITE = asset.sprite("immobilized") -- A6BE `14-09` anim 2/3

local BLAST_FX = new.effect { sprite = asset.sprite("ground-crack"), anim = 0, palette = 0, steps = 18 }
local EXPLOSION_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 18 }
local NOBEAM_TRAIL_FX = new.effect { sprite = NOBEAM_SPRITE, anim = 1, palette = 0, steps = 8 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 12 }
local DEPART_FX = new.effect { sprite = WARP_FLASH_SPRITE, anim = 2, palette = 0, steps = 4 }
local ARRIVE_FX = new.effect { sprite = WARP_FLASH_SPRITE, anim = 3, palette = 0, steps = 4 }

local MAGNUM_TICK_SOUND = asset.sound("magnum-tick") -- A6BE 0xEC
local MAGNUM_LOCKON_SOUND = asset.sound("obstacle-lift") -- A6BE 0xB7 (`0x080C801C`)
local MAGNUM_FIRE_SOUND = asset.sound("cannon") -- A6BE 0x74
local CRACK_SOUND = asset.sound("panel-crack") -- A6BE 0x7B
local RATTON_SOUND = asset.sound("zapring") -- A6BE 0xB0
local BLAST_SOUND = asset.sound("hit-bomb") -- A6BE 0x76
local NOBEAM_SOUND = asset.sound("nobeam") -- A6BE 0x97
local ICEWAVE_SOUND = asset.sound("roll-fly") -- A6BE 0x10C
local ARROW_SOUND = asset.sound("spreader") -- A6BE 0x7D

local OCCUPIED_PANEL = 0x0F880080
local CURSOR_FIRE = element.byte("fire", { "cursor", "break" })

local function dim_hitbox(owner: Object, spec: HitboxSpec)
    hitbox.dim(owner, spec)
end

-- =============================================================================
-- 1. Magnum1 / Magnum2 / Magnum3 (Dim 49 `0x080FC138`, ActorObj `0x40` `0x080C7E6C`)
-- =============================================================================
local function column_has_enemy_panel(col: number, my_side: number): boolean
    for y = 1, 3 do
        local p = field.panel(col, y)
        if p and p.alliance ~= my_side and p.kind ~= "missing" then
            return true
        end
    end
    return false
end

local function step_magnum_col(cur_col: number, dir: number, my_side: number): number
    local c = cur_col
    for _ = 1, 6 do
        c += dir
        if c > 6 then
            c = 1
        elseif c < 1 then
            c = 6
        end
        if column_has_enemy_panel(c, my_side) then
            return c
        end
    end
    return cur_col
end

type MagnumState = {
    mode: number,
    pos_idx: number,
    step_cd: number,
    stage: number,
    ux: number,
    uy: number,
    upal: number,
}

local MAGNUM_CTRL = new.kind {
    id = "magnum/controller",
    pool = "effect",
    state = { mode = "u8", pos_idx = "u8", step_cd = "u8", stage = "u8", ux = "i32", uy = "i32", upal = "u8" },
    update = dimming_chips.phases {
        name = "Magnum",
        effect = function(me: Object)
            local s = me.state :: MagnumState
            local user = me.related1 or battle.player(me.alliance)
            local enemy_mid_x = if me.alliance == 0 then 5 else 2
            local sweep_dir = if s.mode == 1 then me.facing else -me.facing
            if me.phase_init == 0 then
                me.visible = true
                local sprite = me.sprite
                sprite:load(MAGNUM_TARGET_SPRITE)
                sprite.shadow = "with_sprite"
                me.anim, me.anim_loaded = 1, 0xFF
                if s.mode == 2 then
                    s.pos_idx = 3
                elseif s.mode == 1 then
                    local start_before = if me.alliance == 0 then 0 else 7
                    s.pos_idx = step_magnum_col(start_before, sweep_dir, me.alliance)
                else
                    local start_before = if me.alliance == 0 then 7 else 0
                    s.pos_idx = step_magnum_col(start_before, sweep_dir, me.alliance)
                end
                s.step_cd = if s.mode == 3 then 5 else 7
                s.stage = 0
                if user then
                    s.ux, s.uy = user.pos.x, user.pos.y
                    s.upal = user.sprite.palette
                else
                    local fx, fy = field.center(if me.alliance == 0 then 2 else 5, 2)
                    s.ux, s.uy, s.upal = fx, fy, 0
                end
                me.timer = 0
                me.phase_init = 4
            end
            local cx = if s.mode == 2 then enemy_mid_x else s.pos_idx
            local cy = if s.mode == 2 then s.pos_idx else 2
            local region = if s.mode == 2 then regions.region_1d else regions.wide

            if s.stage == 0 then
                me.panel_x, me.panel_y = cx, cy
                me:set_coordinates_from_panel()
                for _, offset in region.panels or {} do
                    local hx = cx + offset[1] * me.facing
                    local hy = cy + offset[2]
                    if field.valid(hx, hy) then
                        field.highlight(hx, hy)
                    end
                end
                local pressed = user ~= nil and user:dimmed_pressed("a")
                if pressed or me.timer >= 180 then
                    -- ROM 0x080FC1D4 + 0x080C7FD0: hide ground MegaMan -> 3t warp into sky (`z = +48px`)!
                    s.stage = 1
                    me.timer = 3
                    me.visible = false
                    if user then
                        navi_chip.warp(user, true)
                        dimming.hide_user(user)
                    end
                else
                    if me.timer > 0 and me.timer % s.step_cd == 0 then
                        if s.mode == 2 then
                            s.pos_idx = if s.pos_idx <= 1 then 3 else (s.pos_idx - 1)
                        else
                            s.pos_idx = step_magnum_col(s.pos_idx, sweep_dir, me.alliance)
                        end
                        battle.play_sound(MAGNUM_TICK_SOUND)
                    end
                    me.timer += 1
                    me:update_sprite_while_dimmed()
                end
            elseif s.stage == 1 then
                me.timer -= 1
                if me.timer == 0 then
                    -- ROM 0x080C7FE6..0x080C800A: airborne MegaMan arrives at `z = +48px` in pose `0x33` (`1t`)!
                    local sky_pos = Vec3.new(s.ux, s.uy, 0x30_0000)
                    battle.effect(sky_pos, ARRIVE_FX)
                    local sprite = me.sprite
                    sprite:load(battle.navi(me.alliance).form.sprite)
                    sprite.shadow = "ground"
                    sprite.palette = s.upal
                    sprite:set_flip(me.alliance)
                    me.pos = sky_pos
                    me.visible = true
                    me.anim, me.anim_loaded = 0x33, 0xFF -- A6BE `00-00` anim 0x33 (3t [END])
                    me:update_sprite_while_dimmed()
                    s.stage = 2
                    me.timer = 1
                end
            elseif s.stage == 2 then
                me.timer -= 1
                if me.timer == 0 then
                    -- ROM 0x080C8018..0x080C8024: pose `0x34` (`6t`) + `0xB7` lock-on sound!
                    me.anim, me.anim_loaded = 0x34, 0xFF
                    battle.play_sound(MAGNUM_LOCKON_SOUND)
                    me:update_sprite_while_dimmed()
                    s.stage = 3
                    me.timer = 6
                else
                    me:update_sprite_while_dimmed()
                end
            elseif s.stage == 3 then
                me.timer -= 1
                if me.timer == 0 then
                    -- ROM 0x080C8034..0x080C803E: pose `0x35` (`MAGNUM_AIM`, `15t` delay before firing)!
                    me.anim, me.anim_loaded = anims.MAGNUM_AIM, 0xFF
                    me:update_sprite_while_dimmed()
                    s.stage = 4
                    me.timer = 15
                else
                    me:update_sprite_while_dimmed()
                end
            elseif s.stage == 4 then
                me.timer -= 1
                me:update_sprite_while_dimmed()
                if me.timer == 0 then
                    -- ROM 0x080C8058..0x080C8264: strike locked 3 panels (`sparks.fire`, `breaking`, `break_empty`)!
                    battle.play_sound(MAGNUM_FIRE_SOUND)
                    dim_hitbox(me, {
                        panel_x = cx,
                        panel_y = cy,
                        element = CURSOR_FIRE,
                        z = 0,
                        region = region,
                        hit_effect = sparks.fire,
                        target = collision.hits_navis,
                        self_type = collision.breaking,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.region_effects(cx, cy, region, me.alliance, BLAST_FX, 0)
                    local broke_any = false
                    for _, offset in region.panels or {} do
                        local px = cx + offset[1] * me.facing
                        local py = cy + offset[2]
                        if field.valid(px, py) and field.break_empty(px, py) then
                            broke_any = true
                        end
                    end
                    if broke_any then
                        battle.play_sound(CRACK_SOUND)
                    end
                    battle.shake_camera(1, 30)
                    s.stage = 5
                    me.timer = 30
                end
            elseif s.stage == 5 then
                me.timer -= 1
                me:update_sprite_while_dimmed()
                if me.timer == 0 then
                    -- ROM 0x080C8082..0x080FC1EE: warp out from sky + restore ground MegaMan (`32t`)!
                    battle.effect(Vec3.new(s.ux, s.uy, 0x30_0000), DEPART_FX)
                    me.visible = false
                    if user then
                        dimming.show_user(user)
                        navi_chip.warp(user, false)
                    end
                    s.stage = 6
                    me.timer = 32
                end
            else
                me.timer -= 1
                if me.timer == 0 then
                    dimming_chips.done(me)
                end
            end
        end,
    },
}

local function magnum_hook(mode: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(MAGNUM_CTRL, user, spec)
        if o then
            (o.state :: MagnumState).mode = mode
        end
        return o
    end
end

-- =============================================================================
-- 2. Ratton1 / Ratton2 / Ratton3 (Atk #0x23: HP=1, dies on holes, 2.5/3.2/4.0 px/t)
-- =============================================================================
type RattonState = {
    speed_fp: number,
    step_ticks: number,
    tick: number,
    pal: number,
    turned: boolean,
    dir_x: number,
    dir_y: number,
}

local function ratton_try_turn(me: Object, s: RattonState)
    if s.turned then
        return
    end
    local opp_side = bit32.bxor(me.alliance, 1)
    for _, opp in battle.alive_actors(opp_side) do
        if not opp:status("dead") and opp.panel_y ~= me.panel_y then
            local behind_or_same = (opp.panel_x - me.panel_x) * me.facing <= 0
            if behind_or_same then
                s.turned = true
                s.dir_x = 0
                s.dir_y = if opp.panel_y > me.panel_y then 1 else -1
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                return
            end
        end
    end
end

local RATTON_KIND = new.kind {
    id = "magnum/ratton",
    pool = "attack",
    state = {
        speed_fp = "i32",
        step_ticks = "u8",
        tick = "u8",
        pal = "u8",
        turned = "bool",
        dir_x = "i8",
        dir_y = "i8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: RattonState
            me.visible = true
            local sprite = me.sprite
            sprite:load(RATTON_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = s.pal
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.hp, me.max_hp = 1, 1
            s.turned = false
            s.dir_x = me.facing
            s.dir_y = 0
            s.tick = 0
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM 0x080D9D0A: `attack_object` vs `hit_by_other_side` (1-HP destructible!), `hit_mod = 2` (mercy flash without flinch)!
            me:setup_collision(collision.attack_object, collision.hit_by_other_side, 2)
            me.collision:set_hit_effect(sparks.blast)
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            -- Destroy if hit enemy (`hit_flags` enemy/obstacle/guard bits) or reduced to 0 HP!
            if battle.over() or me.hp == 0 or c.hit_flags ~= 0 then
                if c.hit_flags ~= 0 then
                    battle.effect(me.pos, EXPLOSION_FX)
                    battle.play_sound(BLAST_SOUND)
                elseif me.hp == 0 then
                    battle.effect(me.pos, PUFF_FX)
                end
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: RattonState
            -- ROM 0x080D9E98: checks backward-column turn at panel centers (Tick 0 and every `step_ticks` = 16/12/10t)!
            if s.tick == 0 then
                ratton_try_turn(me, s)
            end
            s.tick += 1
            if s.tick >= s.step_ticks then
                s.tick = 0
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + s.dir_x * s.speed_fp), int.i32(p.y + s.dir_y * s.speed_fp), p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                battle.effect(me.pos, PUFF_FX)
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            field.highlight(me.panel_x, me.panel_y)
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type ActTimer = { timer: number }

local function make_ratton_action(id: string, speed_fp: number, step_ticks: number, pal: number): Action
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
            -- ROM 0x080B2C10..0x080B2CC2: `0x23` (`34t`) spawns Ratton + `0xB0` on Tick 12, exits Tick 34!
            if s.timer == 12 then
                battle.play_sound(RATTON_SOUND)
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) and field.solid(sx, me.panel_y) then
                    local o = battle.spawn(RATTON_KIND)
                    if o then
                        o.panel_x, o.panel_y = sx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = 0
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        local rs = o.state :: RattonState
                        rs.speed_fp = speed_fp
                        rs.step_ticks = step_ticks
                        rs.pal = pal
                    end
                end
            elseif s.timer >= 34 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 3. NoBeam1 / NoBeam2 / NoBeam3 (Fam 58 `0x080B4324`, Atk #0x81 `0x080E7254`):
--    Checks ONLY `(x - dir, y)` for occupant/obstacle — DUDS COMPLETELY if empty!
--    Fires traveling `0c-36` beam, non-piercing (permanently disarms on first hit!),
--    `hit_mod = 0`, `sparks.heavy`, Paralyze 90t!
-- =============================================================================
type NoBeamState = { tick: number, disarmed: boolean }

local NOBEAM_KIND = new.kind {
    id = "magnum/nobeam",
    pool = "attack",
    state = { tick = "u8", disarmed = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: NoBeamState
            me.visible = true
            local sprite = me.sprite
            sprite:load(NOBEAM_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.tick = 0
            s.disarmed = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision.status_base = statuses.paralyze_90
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: NoBeamState
            -- ROM 0x080E730E: permanently disarms on first hit (NEVER re-arms on later panels)!
            if c.hit_flags ~= 0 then
                s.disarmed = true
                c:set_region(nil)
            end
            s.tick += 1
            if s.tick % 4 == 0 then
                battle.effect(me.pos, NOBEAM_TRAIL_FX, bit32.bxor(me.alliance, 1))
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + me.facing * 0x10_0000), p.y, p.z)
                me:set_panel_from_coordinates()
                if not field.valid(me.panel_x, me.panel_y) then
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
                if not s.disarmed then
                    c.panel_x, c.panel_y = me.panel_x, me.panel_y
                end
            end
            c:present()
            if c.region ~= nil then
                field.highlight(me.panel_x, me.panel_y)
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_nobeam_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.NOBEAM)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            -- ROM 0x080B4364..0x080B43CA: anim `0x3E` (`6t [END]`) fires on Tick 6, recovers 20t -> exits Tick 26!
            if s.timer == 6 then
                local bx = me.panel_x - me.facing
                local has_behind = false
                if field.valid(bx, me.panel_y) then
                    if not field.check(bx, me.panel_y, 0, OCCUPIED_PANEL) then
                        has_behind = true
                    else
                        for _, obj in field.all_objects() do
                            if obj.active and obj.panel_x == bx and obj.panel_y == me.panel_y and obstacle.present(obj) then
                                has_behind = true
                                break
                            end
                        end
                    end
                end
                if has_behind then
                    local sx = me.panel_x + me.facing
                    if field.valid(sx, me.panel_y) then
                        battle.play_sound(NOBEAM_SOUND)
                        local b = battle.spawn(NOBEAM_KIND)
                        if b then
                            b.panel_x, b.panel_y = sx, me.panel_y
                            b.alliance, b.flip = me.alliance, me.flip
                            b.element = 0
                            b:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        end
                    end
                end
            elseif s.timer >= 26 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 4. IceWave1 / IceWave2 / IceWave3 (Fam 38 `0x080B3510`, Atk #0x40 `0x080DDC58`):
--    1 SINGLE continuous sine-wave projectile (`10-25` anim 0, `z = +24px`, ground shadow,
--    `20/15/10` ticks/col, 256-entry sine table `0x0800560C` +/-12px around row midpoint),
--    highlights active panel, shatters (`14-09` anim 4) on body/guard/break hit, SFX `0x10C`!
-- =============================================================================
local SINE_TABLE = math_tables.sine
local ICEWAVE_SHATTER_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 4, palette = 0, steps = 4 }
local ICEWAVE_HEIGHT = 0x18_0000
local ICEWAVE_SHATTER_MASK = 0x0F800003 -- Enemy Navi/body/neutral obstacle (`0x0F800000`) or Guard/Break (`0x3`)
local ICEWAVE_DISARM_MASK = 0x3F800003

type IceWaveState = {
    vel_mag: number,
    phase_step: number,
    phase_acc: number,
    amp_sign: number,
    mid_y: number,
}

local ICEWAVE_KIND = new.kind {
    id = "magnum/icewave",
    pool = "attack",
    state = {
        vel_mag = "i32",
        phase_step = "i32",
        phase_acc = "u32",
        amp_sign = "i8",
        mid_y = "i32",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: IceWaveState
            me.visible = true
            local sprite = me.sprite
            sprite:load(ICEWAVE_SPRITE)
            -- ROM 0x080DDCA4: ground shadow (`part 0` on floor while crystal floats at `z = +24px`)!
            sprite.shadow = "ground"
            me.anim, me.anim_loaded = 0, 0
            sprite:set_animation(0)
            sprite:step()
            me:set_coordinates_from_panel()
            -- ROM 0x080DDCAC..0x080DDCD2: row 1 oscillates down (+1), row 3 up (-1), row 2 random (+/-1).
            local dir_bit = bit32.rshift(battle.rng(), 31)
            if me.panel_y == 3 then
                dir_bit = 1
            elseif me.panel_y == 1 then
                dir_bit = 0
            end
            local amp_sign = if dir_bit == 0 then 1 else -1
            s.amp_sign = amp_sign
            s.mid_y = int.i32(me.pos.y + amp_sign * 0x0C_0000)
            -- ROM 0x080DDCD4..0x080DDCEC: start on back edge of `(panel_x, panel_y)` (`pos.x - facing * 20px`)
            -- with `phase_acc = 0x00C0_0000` (`sin[192] = -256` -> `pos.y = mid_y - 12px * amp_sign = spawn_y`).
            local start_x = int.i32(me.pos.x - me.facing * 0x14_0000)
            me.pos = Vec3.new(start_x, me.pos.y, me.pos.z)
            s.phase_acc = 0x00C0_0000
            me.vel = Vec3.new(me.facing * s.vel_mag, 0, 0)
            me.element = 2 -- aqua
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM 0x080DDD0A: ColRow 0x2F (`attack + own_object`) vs 0x36 (`hit_by_other_side`), `hit_mod = 3`.
            me:setup_collision(collision.attack_object, collision.hit_by_other_side, 3)
            me.collision:set_hit_effect(sparks.aqua)
            me.collision.panel_x, me.collision.panel_y = me.panel_x, me.panel_y
            me.collision:set_region(regions.single)
            me.collision:present()
            if me.collision.region ~= nil then
                field.highlight(me.panel_x, me.panel_y)
            end
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            -- ROM 0x080DDDEC & 0x080DDDC4: shatter (`14-09` anim 4) and destroy on Navi/body/guard/break hit!
            if bit32.btest(c.hit_flags, ICEWAVE_SHATTER_MASK) then
                battle.effect(me.pos, ICEWAVE_SHATTER_FX)
                me.visible = false
                c:set_region(nil)
                c:present()
                me:set_lifecycle("destroy")
                return
            end
            if battle.over() then
                me.visible = false
                c:set_region(nil)
                c:present()
                me:set_lifecycle("destroy")
                return
            end
            local dimmed = battle.dimmed()
            if not dimmed then
                if bit32.btest(c.hit_flags, ICEWAVE_DISARM_MASK) then
                    c:set_region(nil)
                end
                local s = me.state :: IceWaveState
                local phase = bit32.band(s.phase_acc + s.phase_step, 0x00FF_FFFF)
                s.phase_acc = phase
                local sin_val = SINE_TABLE[bit32.rshift(phase, 16) + 1]
                -- `(sin_val * 0x0C_0000) >> 8 == sin_val * 0x0C00` (exact integer, 12px amplitude at sin = +/-256).
                local dy = sin_val * 0x0C00 * s.amp_sign
                local new_y = int.i32(s.mid_y + dy)
                local new_x = int.i32(me.pos.x + me.vel.x)
                me.pos = Vec3.new(new_x, new_y, me.pos.z)
                local px, py = field.panel_at(new_x, new_y, me.alliance)
                local old_x, old_y = me.panel_x, me.panel_y
                me.panel_x, me.panel_y = px, py
                if px ~= old_x or py ~= old_y then
                    c.panel_x, c.panel_y = px, py
                    c:set_region(regions.single)
                end
            end
            -- ROM 0x080DDDAA: destroy once wave exits the 6x3 field!
            if not field.valid(me.panel_x, me.panel_y) then
                me.visible = false
                c:set_region(nil)
                c:present()
                me:set_lifecycle("destroy")
                return
            end
            c:present()
            if not dimmed then
                me:update_sprite()
            end
            -- ROM 0x080DDC6A: highlight current panel whenever collision region is armed.
            if c.region ~= nil then
                field.highlight(me.panel_x, me.panel_y)
            end
        else
            me:destroy()
        end
    end,
}

local function make_icewave_action(id: string, step_ticks: number): Action
    local vel_mag = 0x0028_0000 // step_ticks
    local phase_step = 0x0080_0000 // step_ticks
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            local step = me.step
            if step == 0 then
                -- ROM 0x080B3538: open counter window, hold pose `0x36`.
                me:open_counter_window()
                me:set_animation(anims.FLAMETHROWER)
                me:set_status("using_action", true)
                me.step, me.step_init = 4, 0
            elseif step == 4 then
                -- ROM 0x080B354A (tick 1): spawn IceWave at `(panel_x + facing, panel_y, z + 24px)` + SFX `0x10C`,
                -- then hold pose `0x36` for 60 ticks (`0x080B3576`).
                local sx = int.u8(me.panel_x + me.facing)
                local z = int.i32(me.pos.z + ICEWAVE_HEIGHT)
                local o = battle.spawn(ICEWAVE_KIND, Vec3.new(0, 0, z))
                if o then
                    o.panel_x, o.panel_y = sx, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 2 -- aqua
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    o.run_while_dimmed = true
                    local is = o.state :: IceWaveState
                    is.vel_mag = vel_mag
                    is.phase_step = phase_step
                end
                battle.play_sound(ICEWAVE_SOUND)
                s.timer = 60
                me.step, me.step_init = 8, 0
            else
                -- ROM 0x080B3588: 60-tick recovery -> `chip_lockout = max(chip_lockout, 60)` -> exit attack.
                local t = s.timer - 1
                s.timer = t
                if t == 0 then
                    me:exit_attack()
                end
            end
        end,
    }
end

-- =============================================================================
-- 5. Arrow1 / Arrow2 / Arrow3 (Fam 55 `0x080B41D8`, Atk #0x88 `0x080E80B4`):
--    1 SINGLE diagonal-turning arrow (`04-1d` pal 0/2/4, anim 0/1/3, SFX `0x7D`):
--    flies straight across own area -> pauses 15t on enemy area -> flies diagonally!
-- =============================================================================
type ArrowState = { pal: number, stage: number, step_tick: number, pause_ticks: number, dy: number, vy_fp: number }

local function arrow_pick_diagonal(me: Object): number
    if me.panel_y == 1 then
        return 1
    elseif me.panel_y == 3 then
        return -1
    end
    -- ROM 0x080E830C..0x080E838E: Row 2 draws random sign `d = +/-1`, scans diagonal ray `(x+k*facing, 2+k*d)`
    -- for enemy (`0x0F800000`), else scans opposite ray `(x+k*facing, 2-k*d)`, else defaults to `-1` (up)!
    local d = if bit32.btest(battle.rng(), 1) then 1 else -1
    local opp_side = bit32.bxor(me.alliance, 1)
    for _, sign in { d, -d } do
        local tx = me.panel_x + me.facing
        local ty = 2 + sign
        if field.valid(tx, ty) then
            for _, opp in battle.alive_actors(opp_side) do
                if not opp:status("dead") and opp.panel_x == tx and opp.panel_y == ty then
                    return sign
                end
            end
        end
    end
    return -1
end

local function arrow_lock_diagonal(me: Object, s: ArrowState)
    s.stage = 1
    s.pause_ticks = 15
    local dy = arrow_pick_diagonal(me)
    s.dy = dy
    s.vy_fp = dy * 0x04_CCCC -- ±4.8 px/t (`24px` / 5t)
    me:set_coordinates_from_panel()
    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
    me.anim, me.anim_loaded = if dy > 0 then 1 else 3, 0xFF
end

local ARROW_KIND = new.kind {
    id = "magnum/arrow",
    pool = "attack",
    state = { pal = "u8", stage = "u8", step_tick = "u8", pause_ticks = "u8", dy = "i8", vy_fp = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: ArrowState
            me.visible = true
            local sprite = me.sprite
            sprite:load(ARROW_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = s.pal
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.stage = 0 -- 0=straight across own area, 1=15t pause, 2=diagonal flight
            s.step_tick = 0
            s.pause_ticks = 0
            s.dy = -1
            s.vy_fp = 0
            -- ROM 0x080E8148: check enemy territory immediately on spawn too!
            local init_p = field.panel(me.panel_x, me.panel_y)
            if init_p and init_p.alliance ~= me.alliance then
                arrow_lock_diagonal(me, s)
            end
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.elec)
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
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
            local s = me.state :: ArrowState
            if s.stage == 0 then
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + me.facing * 0x08_0000), p.y, p.z)
                me:set_panel_from_coordinates()
                if not field.valid(me.panel_x, me.panel_y) then
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
                s.step_tick += 1
                if s.step_tick >= 5 then
                    s.step_tick = 0
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                    local cur_p = field.panel(me.panel_x, me.panel_y)
                    if cur_p and cur_p.alliance ~= me.alliance then
                        arrow_lock_diagonal(me, s)
                    end
                end
                c.panel_x, c.panel_y = me.panel_x, me.panel_y
            elseif s.stage == 1 then
                s.pause_ticks -= 1
                if s.pause_ticks == 0 then
                    s.stage = 2
                    s.step_tick = 0
                end
            else
                local old_x, old_y = c.panel_x, c.panel_y
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + me.facing * 0x08_0000), int.i32(p.y + s.vy_fp), p.z)
                me:set_panel_from_coordinates()
                if not field.valid(me.panel_x, me.panel_y) then
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
                -- ROM 0x080E828E..0x080E82FA: only advance collision panel along the true diagonal `(old_x + facing, old_y + dy)`,
                -- and snap to panel center every 5 ticks!
                if me.panel_x == old_x + me.facing and me.panel_y == old_y + s.dy then
                    c.panel_x, c.panel_y = me.panel_x, me.panel_y
                end
                s.step_tick += 1
                if s.step_tick >= 5 then
                    s.step_tick = 0
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                    c.panel_x, c.panel_y = me.panel_x, me.panel_y
                end
            end
            c:present()
            field.highlight(c.panel_x, c.panel_y)
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_arrow_action(id: string, pal: number): Action
    return new.action {
        id = id,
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
            -- ROM 0x080B4200..0x080B425C: fires on Tick 3 (`[0x01]` of buster shoot), recovers 15t -> exits Tick 18!
            if s.timer == 3 then
                battle.play_sound(ARROW_SOUND)
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local o = battle.spawn(ARROW_KIND)
                    if o then
                        o.panel_x, o.panel_y = sx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = 3 -- elec
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(o.state :: ArrowState).pal = pal
                    end
                end
            elseif s.timer >= 18 then
                me:exit_attack()
            end
        end,
    }
end

local magnum1: Chip = {
    codes = { "A", "C", "H", "T", "V" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 0,
    mb = 35,
    damage = 120,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = magnum_hook(1),
}

local magnum2: Chip = {
    codes = { "B", "G", "N", "O", "Z" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 1,
    mb = 55,
    damage = 150,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = magnum_hook(2),
}

local magnum3: Chip = {
    codes = { "D", "F", "I", "S", "W" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 2,
    mb = 75,
    damage = 180,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = magnum_hook(3),
}

local ratton1: Chip = {
    action = make_ratton_action("ratton1/action", 0x02_8000, 16, 0),
    codes = { "A", "C", "F", "H", "J" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 14,
    damage = 80,
    hit_param = 0,
    lockout = 66,
    flags = { "has_damage", "standard_library", "library" },
}

local ratton2: Chip = {
    action = make_ratton_action("ratton2/action", 0x03_5555, 12, 1),
    codes = { "A", "C", "F", "N", "O" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 100,
    hit_param = 0,
    lockout = 50,
    flags = { "has_damage", "standard_library", "library" },
}

local ratton3: Chip = {
    action = make_ratton_action("ratton3/action", 0x04_0000, 10, 2),
    codes = { "A", "C", "F", "R", "S" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 34,
    damage = 120,
    hit_param = 0,
    lockout = 42,
    flags = { "has_damage", "standard_library", "library" },
}

local nobeam1: Chip = {
    action = make_nobeam_action("nobeam1/action"),
    codes = { "C", "F", "G", "K", "W" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 66,
    damage = 200,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

local nobeam2: Chip = {
    action = make_nobeam_action("nobeam2/action"),
    codes = { "E", "I", "S", "U", "Y" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 77,
    damage = 260,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

local nobeam3: Chip = {
    action = make_nobeam_action("nobeam3/action"),
    codes = { "H", "M", "V", "W", "Z" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 88,
    damage = 300,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

local icewave1: Chip = {
    action = make_icewave_action("icewave1/action", 20),
    codes = { "A", "K", "M", "Q", "W", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 0,
    mb = 14,
    damage = 80,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local icewave2: Chip = {
    action = make_icewave_action("icewave2/action", 15),
    codes = { "D", "H", "L", "P", "R", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 1,
    mb = 22,
    damage = 100,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local icewave3: Chip = {
    action = make_icewave_action("icewave3/action", 10),
    codes = { "C", "D", "J", "R", "V" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 2,
    mb = 30,
    damage = 140,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local arrow1: Chip = {
    action = make_arrow_action("arrow1/action", 0),
    codes = { "B", "E", "M", "Q", "T" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 0,
    mb = 40,
    damage = 100,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

local arrow2: Chip = {
    action = make_arrow_action("arrow2/action", 2),
    codes = { "F", "R", "S", "U", "Z" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 1,
    mb = 60,
    damage = 130,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

local arrow3: Chip = {
    action = make_arrow_action("arrow3/action", 4),
    codes = { "A", "H", "J", "N", "P" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 80,
    damage = 160,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

return {
    magnum1 = magnum1,
    magnum2 = magnum2,
    magnum3 = magnum3,
    ratton1 = ratton1,
    ratton2 = ratton2,
    ratton3 = ratton3,
    nobeam1 = nobeam1,
    nobeam2 = nobeam2,
    nobeam3 = nobeam3,
    icewave1 = icewave1,
    icewave2 = icewave2,
    icewave3 = icewave3,
    arrow1 = arrow1,
    arrow2 = arrow2,
    arrow3 = arrow3,
}
