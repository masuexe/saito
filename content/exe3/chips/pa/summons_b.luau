--!strict

local S = require("./shared")
type CountState = { hits: number }
local collision = S.collision
local looks = S.looks
local navi_helpers = S.navi_helpers
local panels = S.panels
local regions = S.regions
local sparks = S.sparks
local SPR = S.SPR
local FX = S.FX
local SFX = S.SFX
local VANISHING_WORLD_OFFSETS = S.VANISHING_WORLD_OFFSETS
local VANISHING_WORLD_REGION = S.VANISHING_WORLD_REGION
local dim_hitbox = S.dim_hitbox
local anims = S.anims
local attachment = S.attachment

-- =============================================================================
-- 25. MstrStyl (0x15F, `0x080FE0A0` -> ActorObj 0x66 `0x080D5620..0x080D5890`):
--     NO AntiNavi; checks `panel_free_of_opp_actors` (`0x080FE158`).
--     70t 3-clone Style split (`0x109`) -> 8 Style-clone strikes (`30t` apart, `100 + bonus` Null,
--     `hit_mod=3`, SFX `0xC5`) -> 60t Style-cycling charge (`anim 0x3A`, SFX `0xB5`) ->
--     9th full-enemy-area `piercing_break` finisher (`SFX 0xE6`, `shake_camera(3, 90)`)!
-- =============================================================================
type OrbitCloneState = { idx: number, tick: number, cx: number, cy: number }
local ORBIT_PALS: { number } = { 3, 6, 9 }
local ORBIT_ANIMS: { number } = { 2, 3, 1 }
local ORBIT_DIRS_X: { number } = { -1, 1, 0 }
local ORBIT_DIRS_Y: { number } = { -1, -1, 1 }

local MSTRSTYL_ORBIT_KIND = new.kind {
    id = "pa/mstrstyl-orbit-clone",
    pool = "effect",
    state = { idx = "u8", tick = "u8", cx = "i32", cy = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local s = me.state :: OrbitCloneState
            local idx = math.clamp(s.idx, 1, 3)
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.megaman)
            sp.shadow = "ground"
            sp.palette = ORBIT_PALS[idx]
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = ORBIT_ANIMS[idx], 0xFF
            me:set_coordinates_from_panel()
            s.cx, s.cy = me.pos.x, me.pos.y
            s.tick = 0
            me.pos = Vec3.new(s.cx, s.cy, 0)
            sp.color_shader = 31 * 0x0421
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: OrbitCloneState
            s.tick += 1
            local idx = math.clamp(s.idx, 1, 3)
            if s.tick == 30 and idx == 1 then
                battle.play_sound(SFX.fade)
            end
            if s.tick > 30 and s.tick <= 61 then
                local dt = s.tick - 30
                local lvl = math.clamp(31 - dt, 0, 31)
                me.sprite.color_shader = lvl * 0x0421
                local dx = ORBIT_DIRS_X[idx] * me.facing * dt * 0x01_4000
                local dy = ORBIT_DIRS_Y[idx] * dt * 0x00_C000
                me.pos = Vec3.new(int.i32(s.cx + dx), int.i32(s.cy + dy), 0)
            elseif s.tick > 91 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:free()
        end
    end,
}

-- 0x080ED878 is read from row 7 down to row 0. Attack animation lengths and
-- contact frames come from MegaMan's 0x2B, 0x1D and 0x39 animation flags.
local STYLES = { 6, 9, 3, 12, 6, 9, 3, 12 }
local STRIKES = {
    { anim = anims.GUTPUNCH_BASE, contact = 5, duration = 30 },
    { anim = anims.SWORD_SWING, contact = 8, duration = 22 },
    { anim = anims.DASH, contact = 7, duration = 7 },
}
local FIST = attachment.look { sprite = asset.sprite("guts-punch"), palette = 0 }
local PUNCH_SOUND = asset.sound("mist-strike")
type StrikeState = { index: number, target_x: number }

local STYLE_STRIKE = new.kind {
    id = "pa/mstrstyl-strike",
    pool = "attack",
    state = { index = "u8", target_x = "u8" },
    update = function(me: Object)
        local s = me.state :: StrikeState
        if battle.over() or me.lifecycle == "destroy" then
            me:free()
            return
        end
        if me.lifecycle == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.megaman)
            sp.shadow = "ground"
            sp.palette = STYLES[s.index]
            sp:set_flip(if s.target_x < me.panel_x then 1 else 0)
            me:set_coordinates_from_panel()
            me.anim, me.anim_loaded = anims.MOVE_ARRIVE, 0xFF
            me.timer = 0
            me:set_lifecycle("update")
        end
        local pattern = (s.index - 1) % 3 + 1
        local strike = STRIKES[pattern]
        local sword = pattern == 2
        local t = me.timer - 4 -- 4t warp in
        if t == 0 then
            me.anim, me.anim_loaded = strike.anim, 0xFF
            if pattern ~= 3 then
                attachment.attach(me, if sword then S.swords.blade else FIST, "related", 0, true)
            end
            battle.play_sound(if sword then SFX.sword else PUNCH_SOUND)
        elseif t == strike.contact then
            dim_hitbox(me, {
                panel_x = s.target_x,
                panel_y = me.panel_y,
                element = 0,
                z = 0x18_0000,
                region = if sword then regions.wide else regions.single,
                hit_effect = if sword then sparks.shock else sparks.heavy,
                target = collision.hits_navis,
                self_type = if sword then collision.slash else collision.attack,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 3,
            })
            if sword then
                local cx, cy = field.center(s.target_x, me.panel_y)
                navi_helpers.dim_effect(Vec3.new(cx, cy, 0x10_0000), FX.wide_slash, if s.target_x < me.panel_x then 1 else 0)
            end
        end
        if t == strike.duration then
            me.related1 = nil
            me.anim, me.anim_loaded = anims.MOVE_DEPART, 0xFF
        elseif t >= strike.duration + 4 then
            me:free()
            return
        end
        me:update_sprite_while_dimmed()
        me.timer += 1
    end,
}

local function spawn_style_strike(me: Object, index: number)
    local tx, ty = S.enemy_target(me.alliance)
    -- 0x080D5858 alternates sides of the target, falling back at the edge.
    local dx = if index % 2 == 1 then 1 else -1
    local x = if field.valid(tx + dx, ty) then tx + dx else tx - dx
    local clone = battle.spawn(STYLE_STRIKE)
    if clone then
        clone.alliance, clone.flip = me.alliance, me.flip
        clone.panel_x, clone.panel_y = x, ty
        clone.run_while_dimmed = true
        clone:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
        local s = clone.state :: StrikeState
        s.index, s.target_x = index, tx
    end
end

local MSTRSTYL_KIND = new.kind {
    id = "pa/mstrstyl-controller",
    pool = "effect",
    state = { hits = "u8" },
    update = navi_helpers.navi_phases {
        name = "MstrStyl",
        no_anti_navi = true,
        user_stays = true,
        post_wait = 15,
        check_spawn = function(me: Object): boolean
            return navi_helpers.panel_free_of_opp_actors(me.panel_x, me.panel_y, me.alliance)
        end,
        appear = function(me: Object): boolean
            if me.phase_init == 0 then
                local user = me.related1 or battle.player(me.alliance)
                if user then
                    dimming.hide_user(user)
                end
                navi_helpers.begin_navi(me, SPR.megaman, 0, true, true, true)
                me.visible = false
                for i = 1, 3 do
                    local c = battle.spawn(MSTRSTYL_ORBIT_KIND)
                    if c then
                        c.panel_x, c.panel_y = me.panel_x, me.panel_y
                        c.alliance, c.flip = me.alliance, me.flip
                        c.run_while_dimmed = true
                        ;(c.state :: OrbitCloneState).idx = i
                    end
                end
                battle.play_sound(SFX.antiswrd) -- ROM 0x080D56D8: 0x109
                me.timer = 0
                me.phase_init = 4
            end
            me.timer += 1
            return me.timer >= 70
        end,
        effect = function(me: Object)
            local s = me.state :: CountState
            if me.phase_init == 0 then
                me.timer = 0
                s.hits = 0
                me.phase_init = 4
            end
            if me.timer > 0 and me.timer % 30 == 0 and s.hits < 8 then
                s.hits += 1
                battle.palette_flash(1, 4, true, true)
                battle.play_sound(SFX.flash)
                spawn_style_strike(me, s.hits)
            elseif me.timer == 300 then
                -- ROM 0x080D577A: show MegaMan in anim 0x3A, charge glow at z=60px, SFX 0xB5, 60t palette cycle!
                me.visible = true
                navi_helpers.set_navi_anim(me, 0x3A)
                me.sprite.palette = 12
                local fx = battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x3C_0000), FX.charge_glow)
                if fx then
                    fx.run_while_dimmed = true
                end
                battle.play_sound(SFX.charge)
            elseif me.timer > 300 and me.timer < 360 then
                local step = (me.timer - 300) // 4
                me.sprite.palette = (12 - (step % 5) * 3)
            elseif me.timer == 360 then
                -- ROM 0x080D57CC..0x080D5826: restore player palette + 9th full-field piercing+breaking finisher!
                local user = me.related1 or battle.player(me.alliance)
                if user then
                    looks.copy(me.sprite, user.sprite, "palette")
                else
                    me.sprite.palette = 0
                end
                local region = regions.other_area[me.alliance]
                dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = region,
                    hit_effect = sparks.blast,
                    target = collision.hits_navis,
                    self_type = collision.piercing_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(me.panel_x, me.panel_y, region, me.alliance, FX.blast, 0x10_0000)
                battle.palette_flash(1, 32, true, true)
                battle.play_sound(SFX.mstrstyl_finish)
                battle.shake_camera(3, 90)
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
            me.timer += 1
            if me.timer >= 450 then
                navi_helpers.abort_navi(me)
            end
        end,
    },
}

-- =============================================================================
-- 26. BassGS (0x138, `0x080FD918` -> `0x080D2D9E..0x080D2E50` -> `0x080EA0C6..0x080EA5B6`):
--     Vanishing World (NO DarkHole check; DOES check `user_panel_solid` at `0x080D2D9E`!):
--     Warps MegaMan out, summons Bass (`08-12`, 49t blue shader + alpha fade-in) + `Eff[0x26]` cloak overlay,
--     spawns `10-54` (`bass-vanish`: `anim 0` 31t + `SFX 0x93` -> `anim 1` 20t -> spawns `10-55` & holds `anim 2` 120t -> `anim 3` 17t),
--     spawns `10-55` (`bass-vanish-beam` at `bass_cx + facing*86px`): white/`anim 0` -> at `t=15` clears white + `anim 1` +
--     `SFX 0xD3` + palette flash + 8-panel diamond `THROWN_PIERCING_BREAK` (ROM row `0x22`), -> at `t=30` `anim 2`, hides at `t=38`!
-- =============================================================================
type BassBeamState = { tick: number, origin_x: number, origin_y: number }

local BASSGS_BEAM_KIND = new.kind {
    id = "pa/bassgs-beam",
    pool = "effect",
    state = { tick = "u8", origin_x = "u8", origin_y = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.bass_vanish_beam) -- `10-55`
            sp.shadow = "with_sprite"
            sp.white = true
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            ;(me.state :: BassBeamState).tick = 0
            battle.play_sound(SFX.vanish) -- SFX `0xD3`
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: BassBeamState
            s.tick += 1
            if s.tick == 15 then
                me.sprite.white = false
                me.anim, me.anim_loaded = 1, 0xFF
                dim_hitbox(me, {
                    panel_x = s.origin_x,
                    panel_y = s.origin_y,
                    element = 0,
                    z = 0,
                    region = VANISHING_WORLD_REGION,
                    hit_effect = sparks.plain,
                    target = collision.hits_navis,
                    self_type = navi_helpers.THROWN_PIERCING_BREAK, -- ROM `col 0x22/0x23`: Invis-piercing + Breaking + Mole!
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.palette_flash(1, 2, true, true)
            elseif s.tick == 30 then
                me.anim, me.anim_loaded = 2, 0xFF
            elseif s.tick >= 38 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:free()
        end
    end,
}

type BassOrbState = { tick: number, origin_x: number, origin_y: number }

local BASSGS_ORB_KIND = new.kind {
    id = "pa/bassgs-orb",
    pool = "effect",
    state = { tick = "u8", origin_x = "u8", origin_y = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.bass_vanish) -- `10-54`
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            ;(me.state :: BassOrbState).tick = 0
            battle.play_sound(SFX.fade) -- SFX `0x93`
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: BassOrbState
            s.tick += 1
            if s.tick == 31 then
                me.anim, me.anim_loaded = 1, 0xFF
            elseif s.tick == 51 then
                me.anim, me.anim_loaded = 2, 0xFF
                local ocx, ocy = field.center(s.origin_x, s.origin_y)
                local dir = if me.alliance == 0 then 1 else -1
                local bx = int.i32(ocx + dir * 0x56_0000)
                local beam = battle.spawn(BASSGS_BEAM_KIND, Vec3.new(bx, ocy, 0))
                if beam then
                    beam.panel_x, beam.panel_y = s.origin_x, s.origin_y
                    beam.alliance, beam.flip = me.alliance, me.flip
                    beam.run_while_dimmed = true
                    beam:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    local bs = beam.state :: BassBeamState
                    bs.origin_x, bs.origin_y = s.origin_x, s.origin_y
                end
            elseif s.tick == 171 then
                me.anim, me.anim_loaded = 3, 0xFF
            elseif s.tick >= 188 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:free()
        end
    end,
}

type BassGsState = { panels: { number }, count: number, idx: number, orb: Object? }

local BASSGS_KIND = new.kind {
    id = "pa/bassgs-controller",
    pool = "effect",
    state = { panels = "u8[8]", count = "u8", idx = "u8", orb = "object" },
    update = navi_helpers.navi_phases {
        name = "BassGS",
        appear = navi_helpers.appear_shader(SPR.bass, 10, 6, 11, 32, function(me: Object, t: number)
            if t == 0 then
                navi_helpers.spawn_synced_overlay(me, SPR.bass, 14, { flip = bit32.bxor(me.alliance, 1) })
            end
        end, false),
        effect = function(me: Object)
            local s = me.state :: BassGsState
            if me.phase_init == 0 then
                -- ROM `A6BE 0x080D2D9E`: hole check after fade-in -> jump straight to `LEAVE` on hole!
                if not navi_helpers.user_panel_solid(me) then
                    navi_helpers.end_navi(me)
                    return
                end
                navi_helpers.set_navi_anim(me, 0x0D)
                s.count = 0
                s.idx = 0
                s.orb = nil
                local bx = me.panel_x + me.facing
                if bx >= 1 and bx <= 6 then
                    local orb = battle.spawn(BASSGS_ORB_KIND)
                    if orb then
                        orb.panel_x, orb.panel_y = bx, me.panel_y
                        orb.alliance, orb.flip = me.alliance, me.flip
                        orb.run_while_dimmed = true
                        orb:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        local os = orb.state :: BassOrbState
                        os.origin_x, os.origin_y = me.panel_x, me.panel_y
                        s.orb = orb
                    end
                end
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 81 then
                -- `51t` orb charge + `30t` beam expand (`t=81`): SFX `0xED` + crack all non-hole panels in diamond!
                battle.play_sound(SFX.bonus)
                battle.shake_camera(3, 60)
                local n = 0
                for _, off in VANISHING_WORLD_OFFSETS do
                    local px = me.panel_x + off[1] * me.facing
                    local py = me.panel_y + off[2]
                    if px >= 1 and px <= 6 and py >= 1 and py <= 3 and field.valid(px, py) and field.solid(px, py) then
                        field.crack(px, py)
                        n += 1
                        s.panels[n] = bit32.bor(px, bit32.lshift(py, 4))
                    end
                end
                s.count = n
                s.idx = 0
            end
            if me.timer >= 81 and me.timer < 141 and (me.timer - 81) % 5 == 0 and s.count > 0 then
                s.idx = (s.idx % s.count) + 1
                local packed = s.panels[s.idx]
                local px, py = bit32.band(packed, 7), bit32.rshift(packed, 4)
                local cx, cy = field.center(px, py)
                local fx = battle.effect(Vec3.new(cx, cy, 0), FX.blast)
                if fx then
                    fx.run_while_dimmed = true
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            local orb = s.orb
            if me.timer >= 188 and (orb == nil or not orb.active) then
                navi_helpers.end_navi(me)
            end
        end,
        leave = navi_helpers.leave_shader_alpha(10, 11),
    },
}


return {
    MSTRSTYL_KIND = MSTRSTYL_KIND,
    BASSGS_KIND = BASSGS_KIND,
}
