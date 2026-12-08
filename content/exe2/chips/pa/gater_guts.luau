--!strict

local S = require("./shared")
local anims = S.anims
local collision = S.collision
local hitbox = S.hitbox
local navi_helpers = S.navi_helpers
local panels = S.panels
local regions = S.regions
local sparks = S.sparks
local SPR = S.SPR
local FX = S.FX
local SFX = S.SFX
local megaman_style_palette = S.megaman_style_palette

-- =============================================================================
-- 11. Gater (`298`): AE2E `DimChip35_Gater` (`0x080C7240`) + `Act 0x4E` (`0x080A1BC4`)
--     + `Act 0x4F` (`0x080A1EC0`) + `Atk 0x88` (`0x080B7A8C`):
--     - Bypasses `AntiNavi`; does NOT strip Barriers or Auras!
--     - Spawns GateMan (`08-0e`) at `(mm.x + facing, mm.y)` (`anim 4` 5f -> `anim 0` 30f), fizzling if blocked/broken.
--     - Synced 3-wave choreography with fanning MegaMan (`00-00` `anim 40`, 30f per wave):
--       Each wave: MegaMan push windup (5f) -> GateMan open chest `anim 5` (8f, `SFX 0x113`) ->
--       3 homing creatures (`4`f apart, `10.0` px/f Euclidean velocity via `atan2/cos/sin`, per-entry `flip_xor`) ->
--       10f hold -> GateMan close chest `anim 7` (8f) -> `anim 0`.
-- =============================================================================
local GATER_CREATURES: { { sprite: SpriteAsset, anim: number, flip_xor: number } } = {
    { sprite = SPR.dash, anim = 0, flip_xor = 0 },
    { sprite = SPR.gater_1, anim = 1, flip_xor = 1 },
    { sprite = SPR.gater_2, anim = 0, flip_xor = 1 },
    { sprite = SPR.gater_3, anim = 0, flip_xor = 1 },
    { sprite = SPR.gater_4, anim = 13, flip_xor = 1 },
    { sprite = SPR.gater_5, anim = 0, flip_xor = 1 },
    { sprite = SPR.gater_6, anim = 0, flip_xor = 1 },
    { sprite = SPR.gater_7, anim = 0, flip_xor = 1 },
}

type GaterShotState = { vx: number, vy: number, pick: number }

local GATER_SOLDIER_KIND = new.kind {
    id = "pa/gater-soldier",
    pool = "attack",
    state = { vx = "i32", vy = "i32", pick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: GaterShotState
            local entry = GATER_CREATURES[(s.pick % 8) + 1]
            me.visible = true
            local sp = me.sprite
            sp:load(entry.sprite)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, entry.flip_xor))
            me.anim, me.anim_loaded = entry.anim, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            me.run_while_dimmed = true
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if c.hit_flags ~= 0 then
                c:set_region(nil)
                local fx = battle.effect(me.pos, FX.gater_blast)
                if fx then
                    fx.run_while_dimmed = true
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GaterShotState
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + s.vx), int.i32(p.y + s.vy), p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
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

-- `Act4F_GaterMegaMan` (`0x080A1EC0`): partner MegaMan actor playing `anim 40` (30f push pose) on each of the 3 waves.
type GaterMegaManState = { push_ticks: number }

local GATER_MEGAMAN_KIND = new.kind {
    id = "pa/gater-megaman",
    pool = "effect",
    state = { push_ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.megaman)
            sp.shadow = "ground"
            sp.palette = megaman_style_palette(me.alliance)
            sp:set_flip(me.alliance)
            -- AE2E `Act4F_GaterMegaMan` (`0x080A1EFA..0x080A1F06`): uses active Style idle anim (`0` / `44..47`).
            local idle = anims.idle(me)
            me.anim, me.anim_loaded = idle, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.run_while_dimmed = true
            ;(me.state :: GaterMegaManState).push_ticks = 0
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local owner = me.related1
            if not owner or not owner.active then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GaterMegaManState
            if s.push_ticks > 0 then
                s.push_ticks -= 1
                if s.push_ticks == 0 then
                    local idle = anims.idle(me)
                    me.anim, me.anim_loaded = idle, 0xFF
                end
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local function gater_round_robin_target(side: number, idx: number): (number, number)
    local opp_side = bit32.bxor(side, 1)
    local enemies = battle.alive_actors(opp_side)
    if #enemies > 0 then
        local pick = enemies[((idx - 1) % #enemies) + 1]
        return pick.panel_x, pick.panel_y
    end
    return navi_helpers.enemy_target(side)
end

type GaterCtrlState = {
    spawned: number,
    wave: number,
    wave_shot: number,
    stage: number,
    fizzled: boolean,
    gate_x: number,
    gate_y: number,
}

local function isqrt(n: number): number
    if n <= 0 then
        return 0
    end
    local x = n
    local y = math.floor((x + 1) / 2)
    while y < x do
        x = y
        y = math.floor((x + math.floor(n / x)) / 2)
    end
    return x
end

local gater_leave_std = navi_helpers.leave_standard()

local GATER_CTRL = new.kind {
    id = "pa/gater-controller",
    pool = "effect",
    state = {
        spawned = "u8",
        wave = "u8",
        wave_shot = "u8",
        stage = "u8",
        fizzled = "bool",
        gate_x = "u8",
        gate_y = "u8",
    },
    update = navi_helpers.navi_phases {
        name = "Gater",
        no_anti_navi = true,
        user_stays = true,
        post_wait = 15,
        appear = function(me: Object): boolean
            local s = me.state :: GaterCtrlState
            if me.phase_init == 0 then
                local side = me.alliance
                local dir = if side == 0 then 1 else -1
                local user = me.related1 or battle.player(side)
                local ux = if user then user.panel_x else me.panel_x
                local uy = if user then user.panel_y else me.panel_y
                local gx = ux + dir
                -- AE2E `DimChip35` (`0x080C733A`) + `Act4E` (`0x080A1C76..0x080A1CD8`):
                -- GateMan floats (does NOT require solid panel!) and warps in with `SFX 0xDE`,
                -- aborting only if out of bounds or occupied (`0x30000000`) after the 30f standoff.
                if not field.valid(gx, uy) then
                    s.fizzled = true
                    battle.play_sound(SFX.fade)
                    return true
                end
                s.fizzled = false
                s.gate_x, s.gate_y = gx, uy
                -- Swap real user for partner MegaMan (`Act4F_GaterMegaMan`) on `(ux, uy)` with zero flicker.
                if user then
                    dimming.hide_user(user)
                end
                local mm = battle.spawn(GATER_MEGAMAN_KIND)
                if mm then
                    mm.panel_x, mm.panel_y = ux, uy
                    mm.alliance, mm.flip = side, me.flip
                    mm.related1 = me
                    mm.run_while_dimmed = true
                    me.related2 = mm
                end
                navi_helpers.begin_navi(me, SPR.gateman, true)
                navi_helpers.move_navi(me, gx, uy, 0)
                battle.play_sound(navi_helpers.SFX.navi_appear)
                me.anim, me.anim_loaded = 4, 0xFF
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 5 then
                me.anim, me.anim_loaded = 0, 0xFF
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 35 then
                if not field.check(s.gate_x, s.gate_y, 0, panels.OCCUPIED) then
                    s.fizzled = true
                end
                return true
            end
            return false
        end,
        effect = function(me: Object)
            local s = me.state :: GaterCtrlState
            if s.fizzled then
                navi_helpers.end_navi(me)
                return
            end
            if me.phase_init == 0 then
                s.spawned = 0
                s.wave = 0
                s.wave_shot = 0
                s.stage = 0
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer > 0 then
                me.timer -= 1
                if me.timer > 0 then
                    me:update_sprite_while_dimmed()
                    return
                end
            end
            if s.stage == 0 then
                -- Start wave (1..3): partner MegaMan plays `anim 40` (30f push pose); signals GateMan after 5f (`0x080A200E`).
                s.wave += 1
                s.wave_shot = 0
                local mm = me.related2
                if mm and mm.active then
                    mm.anim, mm.anim_loaded = 40, 0xFF
                    ;(mm.state :: GaterMegaManState).push_ticks = 30
                end
                s.stage = 1
                me.timer = 5
            elseif s.stage == 1 then
                -- GateMan opens chest: `anim 5` (8f) + `SFX 0x113` (`0x080A1D26..0x080A1D42`).
                me.anim, me.anim_loaded = 5, 0xFF
                battle.play_sound(SFX.gater_open)
                s.stage = 2
                me.timer = 12 -- 8f `anim 5` + 4f initial shot timer (`0x080A1D5C`)
            elseif s.stage == 2 then
                -- Fire 3 homing creatures, `4`f apart (`0x080A1D58..0x080A1D8A`), at exact `10.0 px/f` (`0x080B7BD0..0x080B7BE6`).
                s.spawned += 1
                s.wave_shot += 1
                local side = me.alliance
                local dir = if side == 0 then 1 else -1
                local tx, ty = gater_round_robin_target(side, s.spawned)
                local sx, sy = field.center(s.gate_x, s.gate_y)
                local ex, ey = field.center(tx, ty)
                local dx = ex - sx
                local dy = ey - sy
                local dx8 = math.floor(dx / 0x100)
                local dy8 = math.floor(dy / 0x100)
                local dist8 = isqrt(dx8 * dx8 + dy8 * dy8)
                local vx: number
                local vy: number
                if dist8 > 0 then
                    vx = math.floor(dx8 * 0x0A_0000 / dist8)
                    vy = math.floor(dy8 * 0x0A_0000 / dist8)
                else
                    vx = dir * 0x0A_0000
                    vy = 0
                end
                local o = battle.spawn(GATER_SOLDIER_KIND)
                if o then
                    o.panel_x, o.panel_y = s.gate_x, s.gate_y
                    o.alliance, o.flip = side, me.flip
                    o.element = 0
                    o.run_while_dimmed = true
                    o:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                    local os = o.state :: GaterShotState
                    os.vx = vx
                    os.vy = vy
                    os.pick = battle.rng_positive() % 8
                end
                if s.wave_shot >= 3 then
                    s.stage = 3
                    me.timer = 10
                else
                    me.timer = 4
                end
            elseif s.stage == 3 then
                -- GateMan closes chest: `anim 7` (8f, `0x080A1DA4..0x080A1DB8`).
                me.anim, me.anim_loaded = 7, 0xFF
                s.stage = 4
                me.timer = 8
            else
                -- Wave complete (`0x080A1DC4..0x080A1DD8`): return to `anim 0` for next wave, or leave after wave 3.
                if s.wave < 3 then
                    me.anim, me.anim_loaded = 0, 0xFF
                    s.stage = 0
                    me.timer = 1
                else
                    navi_helpers.end_navi(me)
                    return
                end
            end
            me:update_sprite_while_dimmed()
        end,
        leave = function(me: Object): boolean
            local done = gater_leave_std(me)
            if done then
                local mm = me.related2
                if mm and mm.active then
                    mm:free()
                end
                local user = me.related1 or battle.player(me.alliance)
                if user then
                    dimming.show_user(user)
                end
            end
            return done
        end,
    },
}

-- =============================================================================
-- 12. GtsShoot (`299`): AE2E `DimChip37` (`0x080C7548`) + `Act 0x50` (`0x080A2084`)
--     + `Atk 0x8C` (`0x080B82C4`) + `Eff 0x3B` (`0x080BEE80`):
--     - Bypasses `AntiNavi`; spawns PA GutsMan (`08-0c`, `y -= 1, z -= 1`) ON MegaMan's own panel
--       (`anim 4` 7f `SFX 0xDE` -> `anim 0` 30f while real MegaMan stays visible in front).
--     - Hides real MegaMan, plays GutsMan `anim 7` (`37`f) & spawns `Atk 0x8C` (`00-00`, Style pal,
--       `y += 1, z += 1`, `anim 38` 14f pickup windup) -> launches in `anim 39` (`10.0` px/f, `SFX 0x94`)
--       with ONE attached `Eff 0x3B` (`0c-21 anim 0`) trail following `(x, y - 1, z - 1)`,
--       stopping on first hit (`400` Null `collision.attack`, `hit_mod = 3`)!
--     - GutsMan holds `60`f after `anim 7`, warps out `anim 3` (`5`f) -> `15`f hidden -> restores user -> `15`f wait.
-- =============================================================================
local GTSSHOOT_TRAIL_KIND = new.kind {
    id = "pa/gtsshoot-trail",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local owner = me.related1
            if not owner then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.gtsshoot_trail)
            sp.shadow = "with_sprite"
            -- AE2E `Eff3B` (`0x080BEEC8`): `SpriteSetFlip(alliance)` (NO XOR!).
            sp:set_flip(owner.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            local p = owner.pos
            me.pos = Vec3.new(p.x, int.i32(p.y - 0x01_0000), int.i32(p.z - 0x01_0000))
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local owner = me.related1
            if not owner or not owner.active or not owner.visible or owner.lifecycle == "destroy" then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local p = owner.pos
            me.pos = Vec3.new(p.x, int.i32(p.y - 0x01_0000), int.i32(p.z - 0x01_0000))
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type GtsShootProjState = { pal: number, stage: number }

local GTSSHOOT_PROJ_KIND = new.kind {
    id = "pa/gtsshoot-megaman",
    pool = "attack",
    state = { pal = "u8", stage = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: GtsShootProjState
        if l == "init" then
            if not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.megaman)
            sp.shadow = "with_sprite"
            sp.palette = s.pal
            sp:set_flip(me.alliance)
            -- AE2E `Atk8C` (`0x080B8308..0x080B8318`): `y += 1, z += 1` (in front of GutsMan), `anim 38` (`14`f windup).
            me.anim, me.anim_loaded = anims.GTSSHOOT_WINDUP, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, int.i32(me.pos.y + 0x01_0000), 0x01_0000)
            me.run_while_dimmed = true
            s.stage = 0
            me.timer = 14
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.blast)
            me.collision:set_region(nil)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if s.stage == 0 then
                me.timer -= 1
                if me.timer <= 0 then
                    -- AE2E `0x080B83FA..0x080B841A`: `SFX 0x94`, enable hitbox, switch to `anim 39`, spawn single `Eff3B`!
                    s.stage = 1
                    battle.play_sound(SFX.burst)
                    me.anim, me.anim_loaded = anims.GTSSHOOT_FLY, 0xFF
                    c:set_region(regions.single)
                    local trail = battle.spawn(GTSSHOOT_TRAIL_KIND)
                    if trail then
                        trail.related1 = me
                        trail.alliance = me.alliance
                        trail.run_while_dimmed = true
                    end
                    c.panel_x, c.panel_y = me.panel_x, me.panel_y
                    c:present()
                end
                me:update_sprite_while_dimmed()
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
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
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type GtsShootState = { stage: number, hid_user: boolean }

local GTSSHOOT_CTRL = new.kind {
    id = "pa/gtsshoot-controller",
    pool = "effect",
    state = { stage = "u8", hid_user = "bool" },
    update = navi_helpers.navi_phases {
        name = "GtsShoot",
        no_anti_navi = true,
        user_stays = true,
        pre_wait = 30,
        post_wait = 15,
        appear = function(me: Object): boolean
            if me.phase_init == 0 then
                navi_helpers.begin_navi(me, SPR.gutsman, true, "ground", SFX.navi_appear)
                -- AE2E `Act50` (`0x080A20E0..0x080A20EA`): `y -= 1, z -= 1` behind MegaMan; `anim 4` (`7`f) -> `anim 0` (`30`f).
                me.pos = Vec3.new(me.pos.x, int.i32(me.pos.y - 0x01_0000), -0x01_0000)
                me.anim, me.anim_loaded = 4, 0xFF
                me.timer = 0
                ;(me.state :: GtsShootState).hid_user = false
                me.phase_init = 4
            end
            if me.timer == 7 then
                me.anim, me.anim_loaded = 0, 0xFF
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            return me.timer >= 37
        end,
        effect = function(me: Object)
            local s = me.state :: GtsShootState
            if me.phase_init == 0 then
                s.stage = 0
                local side = me.alliance
                local user = me.related1 or battle.player(side)
                if user then
                    dimming.hide_user(user)
                    s.hid_user = true
                end
                me.anim, me.anim_loaded = 7, 0xFF
                local o = battle.spawn(GTSSHOOT_PROJ_KIND)
                if o then
                    o.panel_x, o.panel_y = me.panel_x, me.panel_y
                    o.alliance, o.flip = side, me.flip
                    o.element = 0
                    o.run_while_dimmed = true
                    o:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                    ;(o.state :: GtsShootProjState).pal = megaman_style_palette(side)
                end
                -- `37`f `anim 7` + `60`f hold (`0x080A2206`) = `97`f.
                me.timer = 97
                me.phase_init = 4
                me:update_sprite_while_dimmed()
                return
            end
            me.timer -= 1
            if me.timer <= 0 then
                navi_helpers.end_navi(me)
            else
                me:update_sprite_while_dimmed()
            end
        end,
        leave = function(me: Object): boolean
            local s = me.state :: GtsShootState
            if me.phase_init == 0 then
                s.stage = 0
                me.anim, me.anim_loaded = 3, 0xFF
                me.timer = 5
                me.phase_init = 4
                me:update_sprite_while_dimmed()
                return false
            end
            me.timer -= 1
            if me.timer > 0 then
                if me.visible then
                    me:update_sprite_while_dimmed()
                end
                return false
            end
            if s.stage == 0 then
                s.stage = 1
                me.visible = false
                me.timer = 15
                return false
            end
            if s.hid_user then
                s.hid_user = false
                local user = me.related1 or battle.player(me.alliance)
                if user then
                    dimming.show_user(user)
                end
            end
            return true
        end,
    },
}


return {
    GATER_CTRL = GATER_CTRL,
    GTSSHOOT_CTRL = GTSSHOOT_CTRL,
}
