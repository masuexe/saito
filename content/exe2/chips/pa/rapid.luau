--!strict

local S = require("./shared")
local anims = S.anims
local attachment = S.attachment
local collision = S.collision
local hitbox = S.hitbox
local panels = S.panels
local regions = S.regions
local sparks = S.sparks
local zeta = S.zeta
local SPR = S.SPR
local LOOKS = S.LOOKS
local FX = S.FX
local SFX = S.SFX
local spawn_rising_puff = S.spawn_rising_puff

-- =============================================================================
-- 1. Zeta (300f = 5.0s) & Omega (600f = 10.0s) Rapid-Fire PA Actions:
--    `z-canon1..3` (`1..3`), `z-ball` (`4`), `z-raton1..3` (`5..7`),
--    `o-canon1..3` (`1..3`), `o-ball` (`4`), `o-raton1..3` (`5..7`)
-- =============================================================================
local function make_zeta_action(id: string, mode_tier: number): Action
    return new.action {
        id = id,
        update = function(me: Object)
            zeta.activate(me, nil, mode_tier, 300)
        end,
    }
end

local function make_omega_action(id: string, mode_tier: number): Action
    return new.action {
        id = id,
        update = function(me: Object)
            zeta.omega(me, nil, mode_tier)
        end,
    }
end

-- =============================================================================
-- 2. H-Burst (`275`, `remaining = 5`) & M-Burst (`283`, `remaining = 10`):
--    AE2E `ChipAct27_Burst` (`0x0808799E`) + `Atk 0x36` (`0x080AC4EE`):
--    - Non-dimming, `15`f shoot hold (`0c-23` muzzle + `SFX 0x7D`), `60`f / `110`f lockout.
--    - `tst remaining, #1` (`0x080AC5FA`): odd `remaining` -> `X`, even `remaining` -> `+`!
--      (`H-Burst` `5..1` = `X, +, X, +, X`; `M-Burst` `10..1` = `+, X, +, X, ...`).
--    - `self_idx = 1` (`collision.attack` non-Invis-piercing), `hit_mod = 0` on ALL waves!
-- =============================================================================
type BurstShotState = { stage: number, remaining: number, tick: number }

local function spawn_burst_wave(me: Object, remaining: number)
    local reg = if bit32.band(remaining, 1) == 1 then regions.x else regions.plus
    hitbox.spawn(me, {
        panel_x = me.panel_x,
        panel_y = me.panel_y,
        element = 0,
        z = 0x10_0000,
        region = reg,
        hit_effect = nil,
        target = collision.hits_navis,
        self_type = collision.attack,
        damage = me.damage,
        stamina = me.stamina,
        hit_mod = 0,
    })
    battle.region_effects(me.panel_x, me.panel_y, reg, me.alliance, FX.burst_wave, 0x10_0000)
end

local BURST_SHOT_KIND = new.kind {
    id = "pa/burst-shot",
    pool = "attack",
    state = { stage = "u8", remaining = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = false
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            local s = me.state :: BurstShotState
            s.stage = 0
            s.tick = 0
            if s.remaining == 0 then
                s.remaining = 5
            end
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.nothing, collision.hits_navis, 0)
            me.collision:set_hit_effect(nil)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.dimmed() then
                if (me.state :: BurstShotState).stage == 0 then
                    c:present()
                end
                return
            end
            local s = me.state :: BurstShotState
            if s.stage == 0 then
                if c.hit_flags ~= 0 then
                    c:set_region(nil)
                    s.stage = 1
                    spawn_burst_wave(me, s.remaining)
                    s.remaining -= 1
                    if s.remaining == 0 then
                        me:set_lifecycle("destroy")
                        return
                    end
                    s.tick = 8
                    return
                end
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) then
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
                c.panel_x, c.panel_y = nx, me.panel_y
                c:present()
            else
                s.tick -= 1
                if s.tick == 0 then
                    spawn_burst_wave(me, s.remaining)
                    s.remaining -= 1
                    if s.remaining == 0 then
                        me:set_lifecycle("destroy")
                        return
                    end
                    s.tick = 8
                end
            end
        else
            me:destroy()
        end
    end,
}

type BurstActState = { timer: number, fired: boolean }

local function make_burst_action(id: string, max_blasts: number): Action
    return new.action {
        id = id,
        state = { timer = "u16", fired = "bool" },
        update = function(me: Object, s: BurstActState)
            if me.step_init == 0 then
                -- AE2E `ChipAct27_Burst` (`0x080879CE`): uses Style buster shoot pose (`mm_runtime[+0x13]`), NOT Cannon raise.
                me:set_animation(anims.buster_shoot(me))
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                s.fired = false
                me.step_init = 4
                return
            end
            if not s.fired then
                s.fired = true
                s.timer = 15
                battle.play_sound(SFX.spreader)
                battle.effect(me.pos, FX.spreader_muzzle, bit32.bxor(me.alliance, me.flip))
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local o = battle.spawn(BURST_SHOT_KIND)
                    if o then
                        o.panel_x, o.panel_y = sx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = 0
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(o.state :: BurstShotState).remaining = max_blasts
                    end
                end
            else
                s.timer -= 1
                if s.timer == 0 then
                    me:exit_attack()
                end
            end
        end,
    }
end

-- =============================================================================
-- 3. Arrows (`288`): AE2E `ChipAct23` (`0x08087778` `sub = 4`) + `Atk 0x24` (`0x080A9C58`):
--    `24`f bow windup (`0c-15` `anim 0`), `10` arrows every `10`f (`SFX 0x7D`, `0c-15` `anim 6`),
--    `4`f/panel, `collision.attack`, `hit_mod = 1` (flinch without mercy flash), `20`f lockout!
-- =============================================================================
type ArrowShotState = { step_tick: number }

local ARROW_SHOT_KIND = new.kind {
    id = "pa/arrow-shot",
    pool = "attack",
    state = { step_tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.arrows_bow)
            sp.shadow = "with_sprite"
            -- AE2E `Atk24` (`0x080A9CC4`): `"0c-15"` faces right natively (`SpriteSetFlip(alliance)`, NO XOR!).
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 6, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            ;(me.state :: ArrowShotState).step_tick = 4
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 1)
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            me:set_lifecycle("update")
            me:update_sprite()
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
            if battle.dimmed() then
                field.highlight(me.panel_x, me.panel_y)
                c:present()
                return
            end
            local s = me.state :: ArrowShotState
            s.step_tick -= 1
            if s.step_tick == 0 then
                s.step_tick = 4
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            end
            field.highlight(me.panel_x, me.panel_y)
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type ArrowsState = { timer: number, shots: number, stage: number }

local ARROWS_ACTION = new.action {
    id = "arrows/action",
    state = { timer = "u16", shots = "u8", stage = "u8" },
    update = function(me: Object, s: ArrowsState)
        if me.step_init == 0 then
            me:set_animation(anims.BOW_DRAW)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, LOOKS.arrows_windup, "related", 0)
            s.timer = 24
            s.shots = 10
            s.stage = 0
            me.step_init = 4
            return
        end
        s.timer -= 1
        if s.stage == 0 then
            if s.timer == 0 then
                if s.shots > 0 then
                    s.shots -= 1
                    local sx = me.panel_x + me.facing
                    if field.valid(sx, me.panel_y) then
                        local o = battle.spawn(ARROW_SHOT_KIND)
                        if o then
                            o.panel_x, o.panel_y = sx, me.panel_y
                            o.alliance, o.flip = me.alliance, me.flip
                            o.element = 0
                            o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        end
                    end
                    me:set_animation(anims.BOW_FIRE)
                    me.anim_loaded = 0xFF
                    attachment.attach(me, LOOKS.arrows_fire, "related", 1)
                    battle.play_sound(SFX.spreader)
                    s.timer = 10
                else
                    me:set_animation(anims.BOW_RETRACT)
                    attachment.attach(me, LOOKS.arrows_end, "related", 2)
                    s.stage = 1
                    s.timer = 8
                end
            end
        else
            if s.timer == 0 then
                me.related1 = nil
                me:exit_attack()
            end
        end
    end,
}

-- =============================================================================
-- 4. UltraBmb (`289`): AE2E `ChipAct28` (`0x08087A54`) + `Atk 0x3A` (`0x080ACE98`):
--    `7`f throw (`SFX 0x77`), `0c-28` `anim 0` seed `46`f arc 3 panels ahead,
--    `400` Null `Break` (`collision.breaking`) `3x3` (`regions.square`), `SFX 0xED`,
--    cracks/breaks all 9 panels (`0x080010D8` -> `PanelApplyGeddon1`), then spawns
--    `5` cascading 3-panel `Eff00[0x25]` (`14-00 anim 1`) blast rings every `8`f (`Region 0x16..0x12`)!
-- =============================================================================
local ULTRABMB_WAVES: { { { number } } } = {
    -- Region 0x16 -> 0x15 -> 0x14 -> 0x13 -> 0x12 (`0x080AD08E`: `r3 = remaining + 0x11` for `5..1`)
    { { -1, -1 }, { 0, 1 }, { 1, 1 } },
    { { 0, -1 }, { -1, 0 }, { 1, 0 } },
    { { 0, 0 }, { 1, -1 }, { -1, 1 } },
    { { 0, -1 }, { 1, 0 }, { -1, 1 } },
    { { -1, -1 }, { 1, -1 }, { 0, 1 } },
}

type UltraBombState = {
    stage: number,
    wave_idx: number,
    land_px: number,
    land_py: number,
    vx: number,
    vy: number,
    vz: number,
    ticks: number,
}

local ULTRABMB_SHOT_KIND = new.kind {
    id = "pa/ultrabmb-shot",
    pool = "attack",
    state = {
        stage = "u8",
        wave_idx = "u8",
        land_px = "i8",
        land_py = "i8",
        vx = "i32",
        vy = "i32",
        vz = "i32",
        ticks = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.treebom_seed)
            sp.shadow = "ground"
            sp:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            local s = me.state :: UltraBombState
            -- AE2E `Atk3A` (`0x080ACE98`) -> ballistic solver `0x08000F2C`:
            -- `speed_xy = 0x02_C000`, `gravity = -0x2800`, `flight = 45` ticks, `vz0 = 0x02_72EF`.
            s.stage = 0
            s.wave_idx = 0
            s.ticks = 45
            s.vx = me.facing * 0x02_C000
            s.vy = 0
            s.vz = 0x02_72EF
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.dimmed() then
                return
            end
            local s = me.state :: UltraBombState
            if s.stage == 0 then
                s.ticks -= 1
                if s.ticks > 0 then
                    local vz = int.i32(s.vz - 0x2800)
                    s.vz = vz
                    local p = me.pos
                    local nz = int.i32(p.z + vz)
                    if nz > 0 then
                        me.pos = Vec3.new(int.i32(p.x + s.vx), int.i32(p.y + s.vy), nz)
                        me:update_sprite()
                        return
                    end
                end
                local lx, ly = s.land_px, s.land_py
                local end_x = (40 * lx - 140) * 0x10000
                local end_y = (24 * ly - 20) * 0x10000
                me.pos = Vec3.new(end_x, end_y, 0)
                me.visible = false
                if field.valid(lx, ly) and field.solid(lx, ly) then
                    hitbox.spawn(me, {
                        panel_x = lx,
                        panel_y = ly,
                        element = 0,
                        z = 0,
                        region = regions.square,
                        hit_effect = sparks.breaking,
                        target = collision.hits_navis,
                        self_type = collision.breaking,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    -- AE2E `0x080AD02A` -> `0x080010D8` (`PanelApplyGeddon1` across all 9 panels of `3x3`!).
                    for dy = -1, 1 do
                        for dx = -1, 1 do
                            local px, py = lx + dx, ly + dy
                            if field.valid(px, py) then
                                field.crack(px, py)
                            end
                        end
                    end
                    battle.effect(Vec3.new(end_x, end_y, 0), FX.napalm_blast)
                    battle.play_sound(SFX.big_blast)
                    s.stage = 1
                    s.wave_idx = 1
                    s.ticks = 2
                    return
                else
                    -- AE2E `0x080AD058`: rising smoke puff (`14-01 anim 1 pal 0`) on miss.
                    spawn_rising_puff(Vec3.new(end_x, end_y, 0), 0)
                    me:set_lifecycle("destroy")
                    return
                end
            else
                s.ticks -= 1
                if s.ticks > 0 then
                    return
                end
                local wave = ULTRABMB_WAVES[s.wave_idx]
                local dir = me.facing
                if wave then
                    for _, pt in wave do
                        local px = s.land_px + pt[1] * dir
                        local py = s.land_py + pt[2] * dir
                        if field.valid(px, py) then
                            local cx, cy = field.center(px, py)
                            battle.effect(Vec3.new(cx, cy, 0), FX.ultrabmb_ring)
                        end
                    end
                end
                s.wave_idx += 1
                if s.wave_idx > #ULTRABMB_WAVES then
                    me:set_lifecycle("destroy")
                else
                    s.ticks = 8
                end
            end
        else
            me:destroy()
        end
    end,
}

type ThrowActState = { timer: number }

local ULTRABMB_ACTION = new.action {
    id = "ultrabmb/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ThrowActState)
        if me.step_init == 0 then
            me:set_animation(anims.BOMB_THROW)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 7 then
            battle.play_sound(SFX.throw)
            local p = me.pos
            local origin = Vec3.new(int.i32(p.x - me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
            local o = battle.spawn(ULTRABMB_SHOT_KIND, origin)
            if o then
                o.panel_x, o.panel_y = me.panel_x, me.panel_y
                o.alliance, o.flip = me.alliance, me.flip
                o.element = 0
                o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                local os = o.state :: UltraBombState
                os.land_px = me.panel_x + me.facing * 3
                os.land_py = me.panel_y
            end
        elseif s.timer >= 19 then
            me:exit_attack()
        end
    end,
}


return {
    make_zeta_action = make_zeta_action,
    make_omega_action = make_omega_action,
    make_burst_action = make_burst_action,
    ARROWS_ACTION = ARROWS_ACTION,
    ULTRABMB_ACTION = ULTRABMB_ACTION,
}
