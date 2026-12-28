--!strict

local h = require("./helpers")
local poltrgst = require("../../lib/poltrgst")
local statuses = require("../../rules/status")

local SPR, FX, SFX = h.SPR, h.FX, h.SFX
local collision, regions, sparks = h.collision, h.regions, h.sparks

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
            -- AE2E 0x080B3270 -> SpawnAtk55_Ratton -> 0x080AFF20: hit_mod = 2.
            me:setup_collision(collision.attack_object, collision.hits_navis, 2)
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
    state = poltrgst.mixin({ dropping = "bool", slide_dir = "i8", slide_tick = "u8" }),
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
            local s = me.state :: PharaohCubeState
            if poltrgst.step(me, s, not s.dropping, function(obj)
                if obj.has_collision then
                    obj.collision:set_region(nil)
                end
                obstacle.unregister(obj)
                h.dim_effect(obj.pos, FX.puff, obj.alliance)
                battle.play_sound(SFX.stone_break)
                obj.visible = false
                obj:set_lifecycle("destroy")
            end) then
                return
            end
            local c = me.collision
            c:remove()
            me.sprite.white = false
            if s.dropping then
                field.highlight(me.panel_x, me.panel_y)
                local nz = math.max(0, int.i32(me.pos.z - 0x05_0000))
                me.pos = Vec3.new(me.pos.x, me.pos.y, nz)
                if nz <= 0 then
                    s.dropping = false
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
                poltrgst.cleanup(s)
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


return {
    MUMMY_RATTON_KIND = MUMMY_RATTON_KIND,
    PHARAOH_CUBE_KIND = PHARAOH_CUBE_KIND,
    BASS_WAVE_KIND = BASS_WAVE_KIND,
    PHARAOH_COFFIN_KIND = PHARAOH_COFFIN_KIND,
    PHARAOH_LASER_KIND = PHARAOH_LASER_KIND,
    BASS_CHARGE_KIND = BASS_CHARGE_KIND,
    GOSPEL_CTRL = GOSPEL_CTRL,
}
