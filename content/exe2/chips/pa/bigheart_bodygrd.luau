--!strict

local S = require("./shared")
local collision = S.collision
local hitbox = S.hitbox
local navi_helpers = S.navi_helpers
local regions = S.regions
local sparks = S.sparks
local SPR = S.SPR
local FX = S.FX
local SFX = S.SFX

-- =============================================================================
-- 13. BigHeart (`300`): AE2E `DimChip0A_Roll` (`0x080C3C80` `dim_sub = 3`)
--     + `Atk 0x38` (`0x080AC938`) + `Eff 0x1E` (`0x080BC9A8`):
--     - Bypasses `AntiNavi` (`0x080C3D0E`); Roll (`10-2d`, `flip = alliance`) warps in (`anim 2` 3f `SFX 0xDE`
--       -> `anim 0` 30f), steps panel-by-panel (`anim 1` 3f `SFX 0xA8` -> step -> `anim 2` 3f) to `(tx - dir, ty)`,
--       plays `anim 3` (`10`f) -> `anim 4` (`60`f whip: tick `0` deals `300` Null `collision.attack`, `hit_mod = 3`,
--       visual sparks every `6`f) -> `anim 5` (`11`f) -> `15`f -> `anim 6` (`10`f) -> `30`f wait -> restores user ->
--       drops `"10-52"` BigHeart (`z = 160` at `4` px/f = `40`f) -> restores 100% Max HP (`check_trap = false`) +
--       `SFX 0x72` + `FX.heal` -> `60`f hold!
-- =============================================================================
type BigHeartCtrlState = {
    stage: number,
    sub: number,
    tx: number,
    ty: number,
    stand_x: number,
    stand_y: number,
    has_target: boolean,
    heart_done: boolean,
}

local BIGHEART_DROP_KIND = new.kind {
    id = "pa/bigheart-drop",
    pool = "effect",
    state = { stage = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: { stage: number }
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.bigheart)
            sp.shadow = "with_sprite"
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0xA0_0000)
            s.stage = 0
            me.timer = 0
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if s.stage == 0 then
                -- AE2E `Eff1E` (`0x080BCA3A`): `z -= 4 px/f` (`40`f from `z = 160`).
                local p = me.pos
                local nz = int.i32(p.z - 0x04_0000)
                if nz >= 0 then
                    me.pos = Vec3.new(p.x, p.y, nz)
                    me:update_sprite_while_dimmed()
                else
                    me.visible = false
                    s.stage = 1
                    me.timer = 60
                    local user = me.related1 or battle.player(me.alliance)
                    if user and not user:status("dead") then
                        user:heal(user.max_hp, false)
                        navi_helpers.dim_effect(user.pos, FX.heal, me.alliance)
                    end
                    battle.play_sound(SFX.recover)
                end
            else
                me.timer -= 1
                if me.timer <= 0 then
                    local ctrl = me.related2
                    if ctrl and ctrl.active then
                        local cs = ctrl.state :: BigHeartCtrlState
                        cs.heart_done = true
                    end
                    me:set_lifecycle("destroy")
                end
            end
        else
            me:destroy()
        end
    end,
}

local BIGHEART_CTRL = new.kind {
    id = "pa/bigheart-controller",
    pool = "effect",
    state = {
        stage = "u8",
        sub = "u8",
        tx = "u8",
        ty = "u8",
        stand_x = "u8",
        stand_y = "u8",
        has_target = "bool",
        heart_done = "bool",
    },
    update = navi_helpers.navi_phases {
        name = "BigHeart",
        no_anti_navi = true,
        pre_wait = 30,
        post_wait = 0,
        appear = function(me: Object): boolean
            local s = me.state :: BigHeartCtrlState
            if me.phase_init == 0 then
                navi_helpers.begin_navi(me, SPR.roll, false, "ground", SFX.navi_appear)
                -- AE2E `Atk38` (`0x080AC9FA`): `anim 2` (`3`f warp-in) -> `anim 0` (`30`f).
                me.anim, me.anim_loaded = 2, 0xFF
                local opp_side = bit32.bxor(me.alliance, 1)
                local dir = if me.alliance == 0 then 1 else -1
                s.has_target = false
                s.heart_done = false
                if #battle.alive_actors(opp_side) > 0 then
                    local tx, ty = navi_helpers.enemy_target(me.alliance)
                    local sx = tx - dir
                    if field.valid(sx, ty) and ((dir > 0 and sx >= me.panel_x) or (dir < 0 and sx <= me.panel_x)) then
                        s.has_target = true
                        s.tx, s.ty = tx, ty
                        s.stand_x, s.stand_y = sx, ty
                    end
                end
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 3 then
                me.anim, me.anim_loaded = 0, 0xFF
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            return me.timer >= 33
        end,
        effect = function(me: Object)
            local s = me.state :: BigHeartCtrlState
            if me.phase_init == 0 then
                s.stage = if s.has_target then 0 else 4
                s.sub = 0
                me.timer = 0
                me.phase_init = 4
            end
            if s.stage == 0 then
                -- AE2E `Atk38` (`0x080ACA60..0x080ACABE`): step 1 panel in x/y per warp hop toward `(stand_x, stand_y)`.
                if s.sub == 0 then
                    if me.panel_x == s.stand_x and me.panel_y == s.stand_y then
                        s.stage = 1
                        me.anim, me.anim_loaded = 3, 0xFF
                        me.timer = 10
                    else
                        s.sub = 1
                        me.anim, me.anim_loaded = 1, 0xFF
                        battle.play_sound(SFX.warp)
                        me.timer = 3
                    end
                elseif s.sub == 1 then
                    me.timer -= 1
                    if me.timer <= 0 then
                        local nx = me.panel_x + if s.stand_x > me.panel_x then 1 elseif s.stand_x < me.panel_x then -1 else 0
                        local ny = me.panel_y + if s.stand_y > me.panel_y then 1 elseif s.stand_y < me.panel_y then -1 else 0
                        navi_helpers.move_navi(me, nx, ny, 0)
                        me.anim, me.anim_loaded = 2, 0xFF
                        s.sub = 2
                        me.timer = 3
                    end
                else
                    me.timer -= 1
                    if me.timer <= 0 then
                        me.anim, me.anim_loaded = 0, 0xFF
                        s.sub = 0
                    end
                end
            elseif s.stage == 1 then
                -- `anim 3` (`10`f) whip startup.
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 2
                    me.anim, me.anim_loaded = 4, 0xFF
                    me.timer = 60
                end
            elseif s.stage == 2 then
                -- AE2E `0x080ACB12..0x080ACB66`: `60`f `anim 4` whip loop (`6`f spark cadence, tick 0 deals `300` dmg!).
                if me.timer % 6 == 0 then
                    if me.timer == 60 then
                        navi_helpers.dim_hitbox(me, {
                            panel_x = s.tx,
                            panel_y = s.ty,
                            element = 0,
                            z = 0x20_0000,
                            region = regions.single,
                            hit_effect = sparks.breaking,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                    else
                        local cx, cy = field.center(s.tx, s.ty)
                        navi_helpers.dim_effect(Vec3.new(cx, cy, 0x20_0000), FX.break_spark, me.alliance)
                    end
                end
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 3
                    me.anim, me.anim_loaded = 5, 0xFF
                    me.timer = 26 -- `11`f `anim 5` + `15`f hold (`0x080ACB7C`)
                end
            elseif s.stage == 3 then
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 4
                    me.anim, me.anim_loaded = 6, 0xFF
                    me.timer = 10
                end
            elseif s.stage == 4 then
                -- `anim 6` (`10`f) departure (also reached immediately if no valid target).
                if me.timer == 0 then
                    me.anim, me.anim_loaded = 6, 0xFF
                    me.timer = 10
                end
                me.timer -= 1
                if me.timer <= 0 then
                    me.visible = false
                    s.stage = 5
                    me.timer = 30
                end
            elseif s.stage == 5 then
                -- AE2E `DimChip0A` (`0x080C3E5A..0x080C3E88`): `30`f wait -> restore user -> spawn `Eff1E` (`10-52`).
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 6
                    local user = me.related1 or battle.player(me.alliance)
                    if user and not user:status("dead") then
                        dimming.show_user(user)
                        local heart = battle.spawn(BIGHEART_DROP_KIND)
                        if heart then
                            heart.panel_x, heart.panel_y = user.panel_x, user.panel_y
                            heart.alliance = me.alliance
                            heart.related1 = user
                            heart.related2 = me
                            heart.run_while_dimmed = true
                        else
                            s.heart_done = true
                        end
                    else
                        s.heart_done = true
                    end
                end
            else
                if s.heart_done then
                    navi_helpers.end_navi(me)
                end
                return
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

-- =============================================================================
-- 14. BodyGrd (`301`): AE2E `DimChip2E` (`0x080C69CC`) + `Act 0x4A` (`0x080A0BB4`) + `Atk 0x23` (`0x080A9A84`):
--     - Bypasses `AntiNavi`; MegaMan stays on the field (`user_stays = true`) while ShadowMan (`08-03`)
--       appears `+20*dir` px in front (`anim 4` 6f `SFX 0xDE` -> `anim 0` 30f + 60f -> `anim 3` 6f `SFX 0x91` -> 15f),
--       then **releases time-freeze** (`DimChip2E` waits 15f and undims)!
--     - In **real-time** (pauses during any subsequent dimming chip, `0x080A0D4A`), rains `18` `Atk 0x23`
--       shurikens (`10-1c`, `run_while_dimmed = false`) every `20`f (`SFX 0xB7`) at the opponent Navi
--       (PvP `0x080A0E2E`) or highest-HP living enemy (PvE `0x080A0E0E`):
--       each highlights target panel `15`f (visible at `timer == 7`), lands with `SFX 0x7B`,
--       `collision.slash`, `hit_mod = 1` (flinch without mercy flash), stays active `2`f / stuck `30`f, blinks `60`f.
-- =============================================================================
local function bodygrd_enemy_target(side: number): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local opp = battle.player(opp_side)
    if opp and not opp:status("dead") and opp.hp > 0 then
        return opp.panel_x, opp.panel_y
    end
    local best: Object? = nil
    for _, act in battle.alive_actors(opp_side) do
        if act.hp > 0 and (best == nil or act.hp >= best.hp) then
            best = act
        end
    end
    if best then
        return best.panel_x, best.panel_y
    end
    return nil, nil
end

type BodyGrdShurikenState = { stage: number, hit_once: boolean }

local BODYGRD_SHURIKEN_KIND = new.kind {
    id = "pa/bodygrd-shuriken",
    pool = "attack",
    state = { stage = "u8", hit_once = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: BodyGrdShurikenState
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = false
            local sp = me.sprite
            sp:load(SPR.shadow_shuriken)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.run_while_dimmed = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.slash, collision.hits_navis, 1)
            me.collision:set_hit_effect(nil)
            me.collision:set_region(nil)
            s.stage = 0
            s.hit_once = false
            me.timer = 15
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if not s.hit_once and c.hit_flags ~= 0 then
                me:hit_spark()
                s.hit_once = true
                c:set_region(nil)
            end

            if s.stage == 0 then
                -- AE2E `0x080A9B64`: highlight target panel 15f; reveal `10-1c anim 0` at `timer == 7`;
                -- impact at `timer == 0` with `SFX 0x7B` and active `hit_mod = 1` slash collision.
                field.highlight(me.panel_x, me.panel_y)
                if me.timer == 7 then
                    me.visible = true
                    me.anim, me.anim_loaded = 0, 0xFF
                end
                me.timer -= 1
                if me.timer == 0 then
                    s.stage = 1
                    me.timer = 30
                    battle.play_sound(SFX.crack)
                    c:set_region(regions.single)
                    c:present()
                end
            elseif s.stage == 1 then
                -- AE2E `0x080A9BA2`: hitbox stays active 2f (`timer == 28` disables), stays stuck 30f.
                if me.timer == 28 then
                    c:set_region(nil)
                end
                me.timer -= 1
                if me.timer == 0 then
                    c:set_region(nil)
                    s.stage = 2
                    me.timer = 60
                elseif not s.hit_once and me.timer > 28 then
                    c:present()
                end
            else
                -- AE2E `0x080A9BC0`: blink every 2f for 60f, then destroy.
                me.timer -= 1
                if me.timer == 0 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.visible = bit32.btest(me.timer, 2)
            end

            if me.visible then
                me:update_sprite()
            end
        else
            me:destroy()
        end
    end,
}

type BodyGrdRainState = { left: number }

local BODYGRD_RAIN_KIND = new.kind {
    id = "pa/bodygrd-rain",
    pool = "effect",
    state = { left = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: BodyGrdRainState
        if l == "init" then
            me.visible = false
            me.run_while_dimmed = false
            -- AE2E `0x080A0D6E`: `count = 19` decremented before spawn -> 18 shurikens, `timer = 20`f apart.
            s.left = 19
            me.timer = 20
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            me.timer -= 1
            if me.timer > 0 then
                return
            end
            s.left -= 1
            if s.left == 0 then
                me:set_lifecycle("destroy")
                return
            end
            local tx, ty = bodygrd_enemy_target(me.alliance)
            if not tx or not ty then
                me:set_lifecycle("destroy")
                return
            end
            local sh = battle.spawn(BODYGRD_SHURIKEN_KIND)
            if sh then
                sh.panel_x, sh.panel_y = tx, ty
                sh.alliance, sh.flip = me.alliance, me.flip
                sh.element = 0
                sh.run_while_dimmed = false
                sh:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
            end
            local cx, _ = field.center(tx, ty)
            local dir = if me.alliance == 0 then 1 else -1
            battle.effect(Vec3.new(int.i32(cx - dir * 60 * 0x10000), 0, 60 * 0x10000), FX.puff, me.alliance)
            battle.play_sound(SFX.shuriken_throw)
            me.timer = 20
        else
            me:destroy()
        end
    end,
}

local BODYGRD_CTRL = new.kind {
    id = "pa/bodygrd-controller",
    pool = "effect",
    state = { stage = "u8" },
    update = navi_helpers.navi_phases {
        name = "BodyGrd",
        no_anti_navi = true,
        user_stays = true,
        pre_wait = 30,
        post_wait = 15,
        appear = function(me: Object): boolean
            if me.phase_init == 0 then
                navi_helpers.begin_navi(me, SPR.shadoman, true, "ground", SFX.navi_appear)
                -- AE2E `0x080A0C14..0x080A0C22`: ShadowMan stands `+20*dir` px in front of MegaMan.
                local dir = if me.alliance == 0 then 1 else -1
                me.pos = Vec3.new(int.i32(me.pos.x + dir * 20 * 0x10000), me.pos.y, 0)
                -- AE2E `Act4A` (`0x080A0C7A`): `anim 4` (`6E`) -> `anim 0` (`30f` + `60f` guard hold).
                me.anim, me.anim_loaded = 4, 0xFF
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 6 then
                me.anim, me.anim_loaded = 0, 0xFF
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            return me.timer >= 96
        end,
        effect = function(me: Object)
            local s = me.state :: { stage: number }
            if me.phase_init == 0 then
                -- AE2E `Act4A` (`0x080A0CFE`): vanish `anim 3` (`6E`, `SFX 0x91`) -> hide `15`f -> release dim!
                s.stage = 0
                me.anim, me.anim_loaded = 3, 0xFF
                battle.play_sound(SFX.invisible)
                me.timer = 6
                me.phase_init = 4
                me:update_sprite_while_dimmed()
                return
            end
            me.timer -= 1
            if me.timer > 0 then
                if me.visible then
                    me:update_sprite_while_dimmed()
                end
                return
            end
            if s.stage == 0 then
                s.stage = 1
                me.visible = false
                me.timer = 15
            else
                local rain = battle.spawn(BODYGRD_RAIN_KIND)
                if rain then
                    rain.panel_x, rain.panel_y = me.panel_x, me.panel_y
                    rain.alliance, rain.flip = me.alliance, me.flip
                    rain.element = 0
                    rain.run_while_dimmed = false
                    rain:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                end
                navi_helpers.end_navi(me)
            end
        end,
        leave = function(_me: Object): boolean
            return true
        end,
    },
}


return {
    BIGHEART_CTRL = BIGHEART_CTRL,
    BODYGRD_CTRL = BODYGRD_CTRL,
}
