--!strict

local S = require("./shared")
local collision = S.collision
local navi_helpers = S.navi_helpers
local panels = S.panels
local regions = S.regions
local sparks = S.sparks
local SPR = S.SPR
local FX = S.FX
local SFX = S.SFX
local megaman_style_palette = S.megaman_style_palette
local random_enemy_panel = S.random_enemy_panel

-- =============================================================================
-- 15. 2xHero (`302`): AE2E `DimChip38` (`0x080C76A8`) + `Act 0x51` (`0x080A22B0`) + `Act 0x52` (`0x080A2588`):
--     - Bypasses `AntiNavi`; hides real MegaMan and spawns TWO offset partners at `(ux, uy)`:
--       * `Act 0x51` MegaMan (`00-00`): shifted `(+10*dir, +8)` px (front-lower)
--       * `Act 0x52` ProtoMan (`08-0d`): shifted `(-10*dir, -8)` px (back-upper), `anim 4` 3f `SFX 0xDE` -> `anim 0`
--     - Synced `30`f ready -> `"14-08"` charge glow (`0 -> 1 -> 2`, `20f / 20f / 25f`) on BOTH + `SFX 0xB5`.
--     - `8` slash waves every `25`f (MegaMan `anim 6` + ProtoMan `anim 5` + `70` Null `collision.slash` `hit_mod = 3`
--       across ALL enemy-owned panels `0xFE82`), with random enemy-panel `Eff00[0x05]` (`SFX 0x6E`) &
--       `Eff00[0x2D]` (`SFX 0x75`) bursts every `10`f -> `30`f hold -> restore user -> ProtoMan `anim 3` (`3`f) -> `15`f!
-- =============================================================================
type HeroState = { stage: number, hits: number, fx_tick: number, slash_seq: number, mm_done: boolean, hid_user: boolean }
type HeroMegaManState = { pal: number, seen_seq: number }

local HERO_MEGAMAN_KIND = new.kind {
    id = "pa/2xhero-megaman",
    pool = "effect",
    state = { pal = "u8", seen_seq = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: HeroMegaManState
        if l == "init" then
            local ctrl = me.related1
            if not ctrl then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.megaman)
            sp.shadow = "ground"
            sp.palette = s.pal
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            local dir = if me.alliance == 0 then 1 else -1
            -- AE2E `Act51` (`0x080A2304..0x080A2312`): `x += 10 * dir, y += 8`.
            me.pos = Vec3.new(int.i32(me.pos.x + dir * 10 * 0x10000), int.i32(me.pos.y + 8 * 0x10000), 0)
            s.seen_seq = 0
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local ctrl = me.related1
            if not ctrl or not ctrl.active or ctrl.lifecycle == "destroy" then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local cs = ctrl.state :: HeroState
            if cs.mm_done then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if cs.slash_seq ~= s.seen_seq then
                s.seen_seq = cs.slash_seq
                me.anim, me.anim_loaded = 6, 0xFF
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local function spawn_hero_charge_both(me: Object, fx: Effect)
    -- AE2E `Act51`/`Act52` (`0x080A23CA..0x080A2444`, `0x080A26DC..0x080A2730`):
    -- `SpawnEffect00` receives `r3 = [r5, #0x3C]` (`z = 0`); `0x14` in `r4` upper half is the 20f duration.
    navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, me.pos.z), fx, 0)
    local mm = me.related2
    if mm and mm.active then
        navi_helpers.dim_effect(Vec3.new(mm.pos.x, mm.pos.y, mm.pos.z), fx, 0)
    end
end

local HERO_CTRL = new.kind {
    id = "pa/2xhero-controller",
    pool = "effect",
    state = { stage = "u8", hits = "u8", fx_tick = "u8", slash_seq = "u8", mm_done = "bool", hid_user = "bool" },
    update = navi_helpers.navi_phases {
        name = "2xHero",
        no_anti_navi = true,
        user_stays = true,
        pre_wait = 30,
        post_wait = 15,
        appear = function(me: Object): boolean
            local s = me.state :: HeroState
            if me.phase_init == 0 then
                local side = me.alliance
                local user = me.related1 or battle.player(side)
                if user then
                    dimming.hide_user(user)
                    s.hid_user = true
                end
                s.mm_done = false
                s.slash_seq = 0
                navi_helpers.begin_navi(me, SPR.protoman, true, "ground", SFX.navi_appear)
                local dir = if side == 0 then 1 else -1
                -- AE2E `Act52` (`0x080A25DC..0x080A25F0`): ProtoMan stands `(-10*dir, -8)` px behind MegaMan.
                me.pos = Vec3.new(int.i32(me.pos.x - dir * 10 * 0x10000), int.i32(me.pos.y - 8 * 0x10000), 0)
                me.anim, me.anim_loaded = 4, 0xFF
                local mm = battle.spawn(HERO_MEGAMAN_KIND)
                if mm then
                    mm.panel_x, mm.panel_y = me.panel_x, me.panel_y
                    mm.alliance, mm.flip = side, me.flip
                    mm.related1 = me
                    mm.run_while_dimmed = true
                    ;(mm.state :: HeroMegaManState).pal = megaman_style_palette(side)
                    me.related2 = mm
                end
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 3 then
                me.anim, me.anim_loaded = 0, 0xFF
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            return me.timer >= 30
        end,
        effect = function(me: Object)
            local s = me.state :: HeroState
            local side = me.alliance
            if me.phase_init == 0 then
                s.stage = 0
                s.hits = 0
                s.fx_tick = 25
                me.timer = 0
                battle.play_sound(SFX.buster_charge)
                spawn_hero_charge_both(me, FX.countdown_3)
                me.phase_init = 4
            end
            if s.stage == 0 then
                me.timer += 1
                if me.timer == 20 then
                    spawn_hero_charge_both(me, FX.countdown_2)
                elseif me.timer == 40 then
                    spawn_hero_charge_both(me, FX.countdown_1)
                elseif me.timer >= 65 then
                    s.stage = 1
                    s.fx_tick = 25
                    me.timer = 25
                end
                me:update_sprite_while_dimmed()
                return
            elseif s.stage == 1 then
                -- AE2E `Act51`/`Act52` (`0x080A2466`/`0x080A2778`): random enemy-panel sparks/slashes every `10`f
                -- (starting at tick 25) and `8` full-area `70` Null sword slashes every `25`f!
                s.fx_tick -= 1
                if s.fx_tick == 0 then
                    s.fx_tick = 10
                    local rx1, ry1 = random_enemy_panel(side)
                    if rx1 and ry1 then
                        local cx, cy = field.center(rx1, ry1)
                        navi_helpers.dim_effect(Vec3.new(cx, cy, 0), FX.burst_spark, 0)
                        battle.play_sound(SFX.buster)
                    end
                    local rx2, ry2 = random_enemy_panel(side)
                    if rx2 and ry2 then
                        local cx, cy = field.center(rx2, ry2)
                        navi_helpers.dim_effect(Vec3.new(cx, cy, 0), FX.hero_slash, side)
                        battle.play_sound(SFX.sword)
                    end
                end
                me.timer -= 1
                if me.timer == 0 then
                    s.hits += 1
                    s.slash_seq += 1
                    me.anim, me.anim_loaded = 5, 0xFF
                    local area = regions.other_area[side]
                    navi_helpers.dim_hitbox(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0x10_0000,
                        region = area,
                        hit_effect = nil,
                        target = collision.hits_navis,
                        self_type = collision.slash,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    if s.hits >= 8 then
                        s.stage = 2
                        me.timer = 30
                    else
                        me.timer = 25
                    end
                end
                me:update_sprite_while_dimmed()
                return
            else
                me.timer -= 1
                if me.timer <= 0 then
                    s.mm_done = true
                    if s.hid_user then
                        s.hid_user = false
                        local user = me.related1 or battle.player(side)
                        if user then
                            dimming.show_user(user)
                        end
                    end
                    navi_helpers.end_navi(me)
                    return
                end
                me:update_sprite_while_dimmed()
            end
        end,
        leave = function(me: Object): boolean
            local s = me.state :: HeroState
            if me.phase_init == 0 then
                s.stage = 0
                s.mm_done = true
                if s.hid_user then
                    s.hid_user = false
                    local user = me.related1 or battle.player(me.alliance)
                    if user then
                        dimming.show_user(user)
                    end
                end
                me.anim, me.anim_loaded = 3, 0xFF
                me.timer = 3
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
            return true
        end,
    },
}

-- =============================================================================
-- 16. Darkness (`303`): AE2E `DimChip41` (`0x080C81F0`) + `Act 0x57` (`0x080A4BBC` `sub = 4`)
--     + `Act 0x59` (`0x080A518C`) + `Atk 0x96` (`0x080B9564`) + `Atk 0x6B` (`0x080B3B60`):
--     - Bypasses `AntiNavi`; `DimCanSpawnGospelHead` (`0x08006BEC`); NO manual barrier strip!
--     - **Simultaneous Intro**: Gospel (`08-07`, cycles palettes `0..5` every `8`f, 3 body parts)
--       at `(2,2)/(5,2)` AND Bass (`08-12` + `10-46` cape) at `(1,2)/(6,2), z = 25` BOTH mosaic-appear (`15`f, `SFX 0xDE`).
--       Bass hovers `90`f -> `anim 3` (`4`f) -> vanishes and signals `sync = 1`.
--     - **Phase 1 (Gospel Breath)**: opens mouth `anim 3` (`40`f) -> spawns `Atk 0x96` (`navis/gospel-breath`,
--       pal `4`, `3000` Null `collision.breaking`, `1-3-3` cone cascading every `3`f) for `180`f (`SFX 0x82` every `15`f)
--       -> closes mouth `anim 5` (`30`f) -> mosaic-vanish `15`f -> `30`f wait -> signals `sync = 2`.
--     - **Phase 2 (Bass Dive + Earthbreaker)**: if an enemy survives and `(tx - dir, ty)` is in bounds,
--       Bass warps to `(tx - dir, ty)` shifted `-80*dir` px, `z = 40`, plays `anim 4` (`4`f) ->
--       `anim 11` + `SFX 0x12B` + `"3 -> 2 -> 1"` (`12`f each at `x - 28*dir, z + 16`) ->
--       `anim 12` (`27`f) + `SFX 0xE1` + `6`f diagonal dive (`vx = 12*dir, vz = -4`), on tick `7` spawns
--       `1x3` `Atk 0x6B` (`10-48`, `12`f, `3000` Null `collision.breaking`, `SFX 0x80` + `field.break_empty`) +
--       `shake_camera(3, 30)` -> holds `30`f -> `anim 3` (`4`f) -> vanishes `15`f -> signals `sync = 3`.
-- =============================================================================
type DarknessState = { stage: number, sync: number, sfx_t: number, pal_t: number, pal_idx: number }
type DarknessBassState = { stage: number, vx: number, vz: number, tx: number, ty: number }

local function darkness_bass_target(side: number): (number?, number?)
    if battle.over() then
        return nil, nil
    end
    local opp_side = bit32.bxor(side, 1)
    local dir = if side == 0 then 1 else -1
    local opp = battle.player(opp_side)
    if opp then
        if opp:status("dead") or opp.hp == 0 then
            return nil, nil
        end
        local bx = opp.panel_x - dir
        if not field.valid(bx, opp.panel_y) then
            return nil, nil
        end
        return opp.panel_x, opp.panel_y
    end
    local best: Object? = nil
    for _, act in battle.alive_actors(opp_side) do
        if act.hp > 0 and (best == nil or act.panel_x < best.panel_x) then
            best = act
        end
    end
    if not best then
        return nil, nil
    end
    local bx = best.panel_x - dir
    if not field.valid(bx, 2) then
        return nil, nil
    end
    return best.panel_x, 2
end

local DARKNESS_PILLAR_KIND = new.kind {
    id = "pa/darkness-pillar",
    pool = "attack",
    state = { hit_once = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: { hit_once: boolean }
        if l == "init" then
            if not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.darkness_pillar)
            sp.shadow = "ground"
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            field.break_empty(me.panel_x, me.panel_y)
            me.run_while_dimmed = true
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.breaking, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(regions.single)
            me.collision:present()
            s.hit_once = false
            me.timer = 12 -- AE2E `10-48 anim 0`: `12E` (6 frames)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if not s.hit_once and c.hit_flags ~= 0 then
                me:hit_spark()
                s.hit_once = true
                c:set_region(nil)
            end
            me.timer -= 1
            if me.timer <= 0 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if not s.hit_once then
                c:present()
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local DARKNESS_BASS_KIND = new.kind {
    id = "pa/darkness-bass",
    pool = "effect",
    state = { stage = "u8", vx = "i32", vz = "i32", tx = "u8", ty = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: DarknessBassState
        local ctrl = me.related1
        if l == "init" then
            if not ctrl then
                me:free()
                return
            end
            local side = me.alliance
            local px = if side == 0 then 1 else 6
            me.panel_x, me.panel_y = px, 2
            local sp = me.sprite
            sp:load(SPR.bass)
            sp.palette = 0
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(side, 1))
            sp.mosaic = 15
            me:set_coordinates_from_panel()
            -- AE2E `0x080A51E4..0x080A51EE`: `z = 25`, `y -= 1` px.
            me.pos = Vec3.new(me.pos.x, int.i32(me.pos.y - 0x10000), 25 * 0x10000)
            me.anim, me.anim_loaded = 0, 0xFF
            me.visible = true
            me.run_while_dimmed = true
            navi_helpers.spawn_companion(me, navi_helpers.COMPANION.BASS_CAPE)
            s.stage = 0
            me.timer = 15
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if not ctrl or ctrl.lifecycle == "destroy" then
                if ctrl and ctrl.lifecycle ~= "destroy" then
                    (ctrl.state :: DarknessState).sync = 3
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local cs = ctrl.state :: DarknessState
            local side = me.alliance
            local dir = if side == 0 then 1 else -1
            if s.stage == 0 then
                -- Mosaic appear `15`f (`0x080A525C`).
                me.sprite.mosaic = me.timer
                me.timer -= 1
                if me.timer == 0 then
                    me.sprite.mosaic = nil
                    s.stage = 1
                    me.timer = 90 -- AE2E `0x080A5290`: `0x5A` = 90f hover standoff
                end
            elseif s.stage == 1 then
                me.timer -= 1
                if me.timer == 0 then
                    me.anim, me.anim_loaded = 3, 0xFF
                    s.stage = 2
                    me.timer = 4 -- AE2E `0x080A52F8`: `4`f vanish anim
                end
            elseif s.stage == 2 then
                me.timer -= 1
                if me.timer == 0 then
                    me.visible = false
                    cs.sync = 1 -- Signal Gospel to begin breath (`0x080A530E`)
                    s.stage = 3
                end
            elseif s.stage == 3 then
                -- Wait for Gospel to finish breath + vanish (`cs.sync == 2`).
                if cs.sync == 2 then
                    local tx, ty = darkness_bass_target(side)
                    if not tx or not ty then
                        cs.sync = 3
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    s.tx, s.ty = tx, ty
                    me.panel_x, me.panel_y = tx - dir, ty
                    me:set_coordinates_from_panel()
                    -- AE2E `0x080A534A..0x080A536C`: start `-80*dir` px behind, `z = 40`, `vx = 12*dir`, `vz = -4`.
                    me.pos = Vec3.new(int.i32(me.pos.x - dir * 80 * 0x10000), me.pos.y, 40 * 0x10000)
                    s.vx = int.i32(dir * 12 * 0x10000)
                    s.vz = -4 * 0x10000
                    me.visible = true
                    me.anim, me.anim_loaded = 4, 0xFF
                    s.stage = 4
                    me.timer = 4 -- `08-12 anim 4`: `4E`
                end
            elseif s.stage == 4 then
                me.timer -= 1
                if me.timer == 0 then
                    -- AE2E `0x080A539A`: `anim 11` + `SFX 0x12B` + `"3"` (`12`f) at `x - 28*dir, z + 16`.
                    me.anim, me.anim_loaded = 11, 0xFF
                    battle.play_sound(SFX.bass_countdown)
                    navi_helpers.dim_effect(
                        Vec3.new(int.i32(me.pos.x - dir * 28 * 0x10000), me.pos.y, int.i32(me.pos.z + 16 * 0x10000)),
                        FX.countdown_bass_3,
                        0
                    )
                    s.stage = 5
                    me.timer = 12
                end
            elseif s.stage == 5 then
                me.timer -= 1
                if me.timer == 0 then
                    navi_helpers.dim_effect(
                        Vec3.new(int.i32(me.pos.x - dir * 28 * 0x10000), me.pos.y, int.i32(me.pos.z + 16 * 0x10000)),
                        FX.countdown_bass_2,
                        0
                    )
                    s.stage = 6
                    me.timer = 12
                end
            elseif s.stage == 6 then
                me.timer -= 1
                if me.timer == 0 then
                    navi_helpers.dim_effect(
                        Vec3.new(int.i32(me.pos.x - dir * 28 * 0x10000), me.pos.y, int.i32(me.pos.z + 16 * 0x10000)),
                        FX.countdown_bass_1,
                        0
                    )
                    s.stage = 7
                    me.timer = 12
                end
            elseif s.stage == 7 then
                me.timer -= 1
                if me.timer == 0 then
                    -- AE2E `0x080A5490`: `anim 12` (`27E`) + `SFX 0xE1` + 6f diagonal dive!
                    me.anim, me.anim_loaded = 12, 0xFF
                    battle.play_sound(SFX.bass_swoop)
                    s.stage = 8
                    me.timer = 0
                end
            elseif s.stage == 8 then
                -- AE2E `0x080A54A6`: dive 6f (`timer < 6`), slam `1x3` `Atk 0x6B` at `timer == 7`, wait `anim 12` (`27E`).
                if me.timer < 6 then
                    me.pos = Vec3.new(int.i32(me.pos.x + s.vx), me.pos.y, int.i32(me.pos.z + s.vz))
                end
                me.timer += 1
                if me.timer == 7 then
                    local word = int.u32(me.damage + me.stamina * 0x10000)
                    for dy = -1, 1 do
                        local py = s.ty + dy
                        if field.valid(s.tx, py) then
                            local pil = battle.spawn(DARKNESS_PILLAR_KIND)
                            if pil then
                                pil.panel_x, pil.panel_y = s.tx, py
                                pil.alliance, pil.flip = side, me.flip
                                pil.element = 0
                                pil.run_while_dimmed = true
                                pil:set_damage_word(word)
                            end
                            battle.play_sound(SFX.heat_pillar)
                        end
                    end
                    battle.shake_camera(3, 30)
                end
                if me.timer >= 27 then
                    s.stage = 9
                    me.timer = 30 -- AE2E `0x080A54DE`: 30f post-slam hold
                end
            elseif s.stage == 9 then
                me.timer -= 1
                if me.timer == 0 then
                    -- AE2E `0x080A55FE`: leave `anim 3` (`4E`) -> hide + `15`f wait.
                    me.anim, me.anim_loaded = 3, 0xFF
                    s.stage = 10
                    me.timer = 4
                end
            elseif s.stage == 10 then
                me.timer -= 1
                if me.timer == 0 then
                    me.visible = false
                    s.stage = 11
                    me.timer = 15
                end
            else
                me.timer -= 1
                if me.timer == 0 then
                    cs.sync = 3
                    me:set_lifecycle("destroy")
                    return
                end
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
        else
            me:destroy()
        end
    end,
}

local function tick_gospel_palette(me: Object, s: DarknessState)
    -- AE2E `0x080A4EDC`: Gospel head (and synced body parts) cycles palettes `0..5` every `8` frames.
    s.pal_t += 1
    if s.pal_t >= 8 then
        s.pal_t = 0
        s.pal_idx = (s.pal_idx + 1) % 6
        me.sprite.palette = s.pal_idx
    end
end

local DARKNESS_CTRL = new.kind {
    id = "pa/darkness-controller",
    pool = "effect",
    state = { stage = "u8", sync = "u8", sfx_t = "u16", pal_t = "u8", pal_idx = "u8" },
    update = navi_helpers.navi_phases {
        name = "Darkness",
        no_anti_navi = true,
        gospel_spawn = true,
        pre_wait = 30,
        post_wait = 15,
        appear = function(me: Object): boolean
            local s = me.state :: DarknessState
            if me.phase_init == 0 then
                local side = me.alliance
                local gx = if side == 0 then 2 else 5
                local dmg = if me.damage > 0 then me.damage else 3000
                me:set_damage_word(int.u32(dmg + me.stamina * 0x10000))
                navi_helpers.begin_navi(me, SPR.gospel, false, "with_sprite", SFX.navi_appear)
                me.sprite.palette = 0
                me.sprite.color_shader = 0
                me.sprite.mosaic = 15
                navi_helpers.move_navi(me, gx, 2, 0)
                navi_helpers.spawn_gospel_bodies(me)
                -- Spawn Bass simultaneously (`DimChip41` `0x080C82CA` & `0x080C82DE`).
                local bass = battle.spawn(DARKNESS_BASS_KIND)
                if bass then
                    bass.related1 = me
                    bass.alliance, bass.flip = side, me.flip
                    bass.element = 0
                    bass.run_while_dimmed = true
                    bass:set_damage_word(int.u32(dmg + me.stamina * 0x10000))
                end
                s.stage = 0
                s.sync = 0
                s.sfx_t = 0
                s.pal_t = 0
                s.pal_idx = 0
                me.timer = 15
                me.phase_init = 4
            end
            tick_gospel_palette(me, s)
            if s.stage == 0 then
                me.sprite.mosaic = me.timer
                me.timer -= 1
                if me.timer == 0 then
                    me.sprite.mosaic = nil
                    s.stage = 1
                    me.timer = 30 -- AE2E `0x080A4D2C`: 30f idle before waiting for Bass signal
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
        effect = function(me: Object)
            local s = me.state :: DarknessState
            local side = me.alliance
            local dir = if side == 0 then 1 else -1
            if me.phase_init == 0 then
                s.stage = 0
                me.phase_init = 4
            end
            if me.visible then
                tick_gospel_palette(me, s)
            end
            if s.stage == 0 then
                -- Wait for Bass to finish 90f standoff & vanish (`sync == 1`, `0x080A4D58`).
                if s.sync == 1 then
                    me.anim, me.anim_loaded = 3, 0xFF -- `08-07 anim 3`: `40E` open mouth
                    me.timer = 40
                    s.stage = 1
                end
            elseif s.stage == 1 then
                me.timer -= 1
                if me.timer == 0 then
                    -- Spawn `Atk 0x96` Gospel Breath (`180`f, pal `4` Darkness purple, Null Break).
                    local word = int.u32(me.damage + me.stamina * 0x10000)
                    navi_helpers.spawn_gospel_breath(me, me.panel_x + dir, 2, 0, 4, word)
                    s.sfx_t = 0
                    me.timer = 180
                    s.stage = 2
                end
            elseif s.stage == 2 then
                -- AE2E `0x080A4B94`: play `SFX 0x82` every `15`f while breath is active.
                if s.sfx_t % 15 == 0 then
                    battle.play_sound(SFX.flame)
                end
                s.sfx_t += 1
                me.timer -= 1
                if me.timer == 0 then
                    me.anim, me.anim_loaded = 5, 0xFF -- `08-07 anim 5`: close mouth (`30`f hold, `0x080A4E28`)
                    me.timer = 30
                    s.stage = 3
                end
            elseif s.stage == 3 then
                me.timer -= 1
                if me.timer == 0 then
                    s.stage = 4
                    me.timer = 0 -- Mosaic vanish `0..14` (`15`f, `0x080A4E64`)
                end
            elseif s.stage == 4 then
                me.sprite.mosaic = me.timer
                me.timer += 1
                if me.timer >= 15 then
                    me.sprite.mosaic = 15
                    me.visible = false
                    s.stage = 5
                    me.timer = 30 -- AE2E `0x080A4EA8`: 30f wait after vanish before Bass phase
                end
            elseif s.stage == 5 then
                me.timer -= 1
                if me.timer == 0 then
                    if s.sync < 2 then
                        s.sync = 2 -- Signal Bass to dive (`0x080A4EC4`) without clobbering `sync == 3`
                    end
                    s.stage = 6
                end
            else
                -- Wait for Bass to finish (`sync == 3`).
                if s.sync >= 3 then
                    navi_helpers.end_navi(me)
                    return
                end
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
        end,
        leave = function(_me: Object): boolean
            return true
        end,
    },
}

local function darkness_damage(_side: number, _chip: Chip): number
    return 3000
end


return {
    HERO_CTRL = HERO_CTRL,
    DARKNESS_CTRL = DARKNESS_CTRL,
    darkness_damage = darkness_damage,
}
