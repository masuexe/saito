--!strict
-- EXE3 Navi Chips Part 1 (43 chips, ROM-verified against A6BE `bn3.gba`):
--   FlashMan V1-V5, PlantMan V1-V5, ProtoMan V1-V5, BowlMan V1-V5, MistMan V1-V5,
--   Roll V1-V3, GutsMan V1-V5, BeastMan V1-V5, BubblMan V1-V5.

local collision = require("../../rules/collision")
local dimming_chips = require("@exelib/dimming")
local h = require("./helpers")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")
local statuses = require("../../rules/status")

-- =============================================================================
-- 1. FlashMan (V1-V5, 0x0E8..0x0EC): A6BE Actor 0x03 (0x080B6791).
--    Checks user solid panel, hits ALL opponent actors anywhere on field (even
--    stolen panels) with piercing_break & hit_mod=0 (NO mercy flash!), and
--    applies tier-scaled Paralyze (90 / 140 / 190 / 190 / 190 frames).
-- =============================================================================
local FLASH_PARALYZE: { Status } = {
    statuses.paralyze_90,
    statuses.paralyze_140,
    statuses.paralyze_190,
    statuses.paralyze_190,
    statuses.paralyze_190,
}

type TierState = { tier: number }

local FLASHMAN_KIND = new.kind {
    id = "navis/flashman-controller",
    pool = "effect",
    state = { tier = "u8" },
    update = h.navi_phases {
        name = "FlashMan",
        appear = h.appear_flashman(),
        effect = function(me: Object)
            local s = me.state :: TierState
            if me.phase_init == 0 then
                h.set_navi_anim(me, 6)
                me.sprite.palette = 0
                me.timer = 0
                me.phase_init = 4
            end
            local t = me.timer
            if t == 23 then
                -- ROM 0x080B690E: stage-only white flash (variant 0, 30t), SFX 0xC5, full-field hitbox!
                battle.palette_flash(0, 30, true, false)
                battle.play_sound(h.FLASHMAN_FLASH_SOUND)
                local para = FLASH_PARALYZE[s.tier] or statuses.paralyze_90
                -- ROM 0x080B6944: regions 0x85/0x84 hit every opponent actor anywhere on field, hit_mod=0!
                h.dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 3,
                    z = 0x10_0000,
                    region = regions.field,
                    hit_effect = sparks.elec,
                    target = collision.hits_navis,
                    self_type = collision.piercing_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 0,
                    status = para,
                })
                me.sprite.palette = 0
            elseif t > 23 then
                -- ROM 0x080B665C: 4t on pal 0, then cycles pal 1 -> 2 -> 0 every 2t!
                if t >= 27 then
                    me.sprite.palette = (((t - 27) // 2 + 1) % 3)
                end
                if t == 63 then
                    h.set_navi_anim(me, 7)
                end
            end
            me:update_sprite_while_dimmed()
            me.timer = t + 1
            if me.timer >= 91 then
                h.end_navi(me)
            end
        end,
        leave = h.leave_flashman(),
    },
}

local function flashman_hook(tier: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(FLASHMAN_KIND, user, spec, true)
        if o then
            (o.state :: TierState).tier = tier
        end
        return o
    end
end

-- =============================================================================
-- 2. PlantMan (V1-V5, 0x0FC..0x100): A6BE Actor 0x2E (0x080C2389).
--    Checks user solid panel, strikes ALL solid enemy-area panels 4 times
--    every 15f with piercing_break & hit_mod=0 (NO mercy flash -> bind combo!),
--    vine FX (14-17), SFX 0xFF, and tier-scaled Bind (120/180/240f) on hit 4.
-- =============================================================================
local PLANT_BIND: { Status } = {
    statuses.paralyze,
    statuses.paralyze_180,
    statuses.paralyze_240,
    statuses.paralyze_240,
    statuses.paralyze_240,
}

type PlantState = { tier: number, hits: number }

local PLANTMAN_KIND = new.kind {
    id = "navis/plantman-controller",
    pool = "effect",
    state = { tier = "u8", hits = "u8" },
    update = h.navi_phases {
        name = "PlantMan",
        appear = h.appear_plantman(),
        effect = function(me: Object)
            local s = me.state :: PlantState
            if me.phase_init == 0 then
                h.set_navi_anim(me, 3)
                battle.play_sound(h.VINES_SOUND)
                me.timer = 0
                s.hits = 0
                me.phase_init = 4
            end
            if me.timer == 20 then
                h.set_navi_anim(me, 5)
            end
            if me.timer >= 24 and (me.timer - 24) % 15 == 0 and s.hits < 4 then
                s.hits += 1
                local last = s.hits == 4
                -- ROM 0x080C252E: regions 0x88 (solid right) / 0x87 (solid left), hit_mod=0 on ALL 4 hits!
                local solid_other = if me.alliance == 0 then regions.field_solid_right else regions.field_solid_left
                h.dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 4,
                    z = 0x10_0000,
                    region = solid_other,
                    hit_effect = sparks.wood,
                    target = collision.hits_navis,
                    self_type = collision.piercing_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 0,
                    status = if last then (PLANT_BIND[s.tier] or statuses.paralyze) else nil,
                })
                if s.hits == 1 then
                    battle.region_effects(me.panel_x, me.panel_y, solid_other, me.alliance, h.WOOD_VINES_FX, 0x08_0000)
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 84 then
                h.end_navi(me)
            end
        end,
        leave = h.leave_shader_alpha(5, 0),
    },
}

local function plantman_hook(tier: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(PLANTMAN_KIND, user, spec, true)
        if o then
            (o.state :: PlantState).tier = tier
        end
        return o
    end
end

-- =============================================================================
-- 3. ProtoMan (V1-V5, 0x0E3..0x0E7): A6BE Actor 0x5A (0x080D18F1).
--    Checks landing panel (tx - dir, ty) is valid, solid & unoccupied (aborts
--    if blocked/hole/edge!), warps (14-09, SFX 0xA8), WideSword slash using
--    `collision.piercing_slash` (SFX 0x75), anim 4->0->3->4->5->3.
-- =============================================================================
type ProtoState = { target_x: number, target_y: number, stand_x: number, home_x: number, home_y: number }

local PROTOMAN_KIND = new.kind {
    id = "navis/protoman-controller",
    pool = "effect",
    state = { target_x = "u8", target_y = "u8", stand_x = "u8", home_x = "u8", home_y = "u8" },
    update = h.navi_phases {
        name = "ProtoMan",
        appear = h.appear_beam(h.PROTOMAN_SPRITE, 30, 4),
        effect = function(me: Object)
            local s = me.state :: ProtoState
            if me.phase_init == 0 then
                s.home_x, s.home_y = me.panel_x, me.panel_y
                local tx, ty = h.enemy_target(me.alliance)
                local stand_x = tx - me.facing
                s.target_x, s.target_y, s.stand_x = tx, ty, stand_x
                -- ROM 0x080D1CA4: landing panel in front of opponent must be valid, solid & unoccupied (or user's own panel)!
                local user = me.related1 or battle.player(me.alliance)
                local is_user_panel = user ~= nil and user.panel_x == stand_x and user.panel_y == ty
                local can_stand = field.valid(stand_x, ty)
                    and field.solid(stand_x, ty)
                    and (is_user_panel or field.check(stand_x, ty, h.SOLID_PANEL, h.OCCUPIED_PANEL))
                if not can_stand then
                    h.end_navi(me)
                    return
                end
                h.set_navi_anim(me, 3)
                h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), h.WARP_OUT_FX)
                battle.play_sound(h.WARP_SOUND)
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 2 then
                me.visible = false
            elseif me.timer == 4 then
                h.move_navi(me, s.stand_x, s.target_y)
                me.visible = true
                h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), h.WARP_IN_FX)
                h.set_navi_anim(me, 5)
            elseif me.timer == 16 then
                h.dim_hitbox(me, {
                    panel_x = s.target_x,
                    panel_y = s.target_y,
                    element = 0,
                    z = 0x20_0000,
                    region = regions.wide,
                    hit_effect = sparks.heavy,
                    target = collision.hits_navis,
                    self_type = collision.piercing_slash,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                local cx, cy = field.center(s.target_x, s.target_y)
                h.dim_effect(Vec3.new(cx, cy, 0x10_0000), h.SLASH_FX, me.alliance)
                battle.play_sound(h.SWORD_SOUND)
            elseif me.timer == 38 then
                h.set_navi_anim(me, 3)
                h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), h.WARP_OUT_FX)
                battle.play_sound(h.WARP_SOUND)
            elseif me.timer == 40 then
                h.move_navi(me, s.home_x, s.home_y)
                h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), h.WARP_IN_FX)
                h.set_navi_anim(me, 0)
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
            me.timer += 1
            if me.timer >= 46 then
                h.end_navi(me)
            end
        end,
        leave = h.leave_beam(3, 15),
    },
}

-- =============================================================================
-- 4. BowlMan (V1-V5, 0x11F..0x123): A6BE Actor 0x52 (0x080CDDC1).
--    Checks user solid panel, sets Bowling Pins (Atk 0x8A, 50 fixed dmg) ahead
--    along BowlMan's row until blocked/hole, rolls Bowling Ball (Atk 0x8B, chip
--    dmg, 7 px/f, stopped by holes), launching each struck pin as a Flying Pin
--    (Atk 0x89, 50 dmg, parabolic arc homing onto an enemy panel)!
-- =============================================================================
type FlyPinState = {
    start_x: number,
    start_y: number,
    target_px: number,
    target_py: number,
    elapsed: number,
    duration: number,
}

local BOWL_FLY_PIN_KIND = new.kind {
    id = "navis/bowlman-fly-pin",
    pool = "attack",
    state = {
        start_x = "i32",
        start_y = "i32",
        target_px = "u8",
        target_py = "u8",
        elapsed = "u8",
        duration = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: FlyPinState
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.BOWLMAN_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 12, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            s.start_x, s.start_y = cx, cy
            s.elapsed = 0
            s.duration = 16
            me.pos = Vec3.new(cx, cy, 0x10_0000)
            battle.play_sound(h.BOWL_STRIKE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: FlyPinState
            s.elapsed += 1
            local tx, ty = s.target_px, s.target_py
            local end_x, end_y = field.center(tx, ty)
            local frac = math.min(1, s.elapsed / s.duration)
            local px = int.i32(s.start_x + math.floor((end_x - s.start_x) * frac))
            local py = int.i32(s.start_y + math.floor((end_y - s.start_y) * frac))
            local arc_z = int.i32(math.floor(4 * frac * (1 - frac) * 0x48_0000))
            me.pos = Vec3.new(px, py, arc_z)
            if s.elapsed >= s.duration then
                h.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.breaking,
                    target = collision.hits_navis,
                    self_type = collision.piercing_break,
                    damage = 50,
                    hit_mod = 3,
                })
                battle.effect(Vec3.new(end_x, end_y, 0x10_0000), h.IMPACT_FX)
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type BowlPinState = { life: number }

local BOWL_PIN_KIND = new.kind {
    id = "navis/bowlman-pin",
    pool = "attack",
    state = { life = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.BOWLMAN_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 11, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            battle.play_sound(h.BOWL_PIN_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local s = me.state :: BowlPinState
            if battle.over() or s.life == 0 then
                me:set_lifecycle("destroy")
                return
            end
            s.life -= 1
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type BowlBallState = { tick: number }

local BOWL_BALL_KIND = new.kind {
    id = "navis/bowlman-ball",
    pool = "attack",
    state = { tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.BOWLMAN_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 13, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            ;(me.state :: BowlBallState).tick = 0
            battle.play_sound(h.BOWL_ROLL_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: BowlBallState
            if s.tick == 0 then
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
            s.tick += 1
            if s.tick >= 6 then
                s.tick = 0
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) or not field.solid(nx, me.panel_y) then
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

type BowlState = {
    aborted: boolean,
    pin_xs: { number },
    pin_count: number,
    pins_placed: number,
    ball_launched: boolean,
    ball_step: number,
}

local BOWLMAN_KIND = new.kind {
    id = "navis/bowlman-controller",
    pool = "effect",
    state = {
        aborted = "bool",
        pin_xs = "u8[6]",
        pin_count = "u8",
        pins_placed = "u8",
        ball_launched = "bool",
        ball_step = "u8",
    },
    update = h.navi_phases {
        name = "BowlMan",
        appear = h.appear_alpha(h.BOWLMAN_SPRITE, false),
        effect = function(me: Object)
            local s = me.state :: BowlState
            if me.phase_init == 0 then
                me.timer = 0
                s.aborted = not h.user_panel_solid(me)
                s.pin_count = 0
                s.pins_placed = 0
                s.ball_launched = false
                s.ball_step = 0
                if s.aborted then
                    h.end_navi(me)
                    return
                end
                local x = me.panel_x + me.facing
                while field.valid(x, me.panel_y) do
                    if not field.check(x, me.panel_y, h.SOLID_PANEL, h.OCCUPIED_PANEL) then
                        break
                    end
                    s.pin_count += 1
                    s.pin_xs[s.pin_count] = x
                    x += me.facing
                end
                me.phase_init = 4
            end
            local roll_start = 61
            -- Set pins sequentially every 6f along BowlMan's row during the 61t prep window.
            if me.timer >= 6 and (me.timer - 6) % 6 == 0 and s.pins_placed < s.pin_count then
                s.pins_placed += 1
                local px = s.pin_xs[s.pins_placed]
                local pin = battle.spawn(BOWL_PIN_KIND)
                if pin then
                    pin.panel_x, pin.panel_y = px, me.panel_y
                    pin.alliance, pin.flip = me.alliance, me.flip
                    pin.run_while_dimmed = true
                    local strike_at = roll_start + (s.pins_placed - 1) * 6
                    ;(pin.state :: BowlPinState).life = math.max(1, strike_at - me.timer)
                end
            end
            if me.timer == 50 then
                h.set_navi_anim(me, 6)
            elseif me.timer == roll_start and not s.ball_launched then
                s.ball_launched = true
                h.set_navi_anim(me, 7)
                local bx = me.panel_x + me.facing
                if field.valid(bx, me.panel_y) and field.solid(bx, me.panel_y) then
                    local ball = battle.spawn(BOWL_BALL_KIND)
                    if ball then
                        ball.panel_x, ball.panel_y = bx, me.panel_y
                        ball.alliance, ball.flip = me.alliance, me.flip
                        ball.run_while_dimmed = true
                        ball:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    end
                end
            end
            -- Launch Flying Pins as the ball crosses each pin panel (every 6f).
            if s.ball_launched and s.ball_step < s.pin_count and me.timer == roll_start + s.ball_step * 6 then
                s.ball_step += 1
                local px = s.pin_xs[s.ball_step]
                local tx, ty = h.enemy_target(me.alliance)
                if s.ball_step > 1 then
                    local rx, ry = h.random_enemy_panel(me.alliance, false)
                    if rx and ry then
                        tx, ty = rx, ry
                    end
                end
                local fp = battle.spawn(BOWL_FLY_PIN_KIND)
                if fp then
                    fp.panel_x, fp.panel_y = px, me.panel_y
                    fp.alliance, fp.flip = me.alliance, me.flip
                    fp.run_while_dimmed = true
                    local fps = fp.state :: FlyPinState
                    fps.target_px, fps.target_py = tx, ty
                end
            end
            local finish_at = roll_start + math.max(s.pin_count, 1) * 6 + 34
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= finish_at then
                h.end_navi(me)
            end
        end,
        leave = h.leave_alpha(31, 0),
    },
}

-- =============================================================================
-- 5. MistMan (V1-V5, 0x11A..0x11E): A6BE Actor 0x4E (0x080CC7F1) -> Atk 0x85.
--    Checks user solid panel, summons MistMan's Lamp (`08-0d`) on MegaMan's panel,
--    and spawns MistMan Ghosts (`10-49` cloud -> `10-44` MistMan anim 3->4->5) on
--    valid solid unoccupied enemy-side panels immediately in front (`ex - dir`)
--    and behind (`ex + dir`) every enemy (max 2 hits/target, 1 against wall, 0 if boxed).
-- =============================================================================
type MistGhostState = { target_x: number, target_y: number, tick: number }

local MIST_GHOST_KIND = new.kind {
    id = "navis/mistman-ghost",
    pool = "attack",
    state = { target_x = "u8", target_y = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.MISTMAN_SPRITE)
            sprite.shadow = "ground"
            -- Face toward target panel.
            local s = me.state :: MistGhostState
            local face_right = s.target_x > me.panel_x
            sprite:set_flip(if face_right then 1 else 0)
            me.anim, me.anim_loaded = 3, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.tick = 0
            battle.effect(me.pos, h.MIST_CLOUD_FX)
            battle.play_sound(h.ARRIVE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: MistGhostState
            if s.tick == 8 then
                me.anim, me.anim_loaded = 4, 0xFF
            elseif s.tick == 12 then
                me.anim, me.anim_loaded = 5, 0xFF
                h.dim_hitbox(me, {
                    panel_x = s.target_x,
                    panel_y = s.target_y,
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
                local cx, cy = field.center(s.target_x, s.target_y)
                battle.effect(Vec3.new(cx, cy, 0x10_0000), h.BURST_FX)
                battle.play_sound(h.MIST_STRIKE_SOUND)
            elseif s.tick >= 22 then
                battle.effect(me.pos, h.MIST_CLOUD_FX)
                me:set_lifecycle("destroy")
                return
            end
            s.tick += 1
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type MistState = {
    aborted: boolean,
    ghost_count: number,
    spawned: number,
    ghost_x: { number },
    ghost_y: { number },
    tgt_x: { number },
    tgt_y: { number },
}

local MISTMAN_KIND = new.kind {
    id = "navis/mistman-controller",
    pool = "effect",
    state = {
        aborted = "bool",
        ghost_count = "u8",
        spawned = "u8",
        ghost_x = "u8[6]",
        ghost_y = "u8[6]",
        tgt_x = "u8[6]",
        tgt_y = "u8[6]",
    },
    update = h.navi_phases {
        name = "MistMan",
        appear = h.appear_alpha(h.MISTMAN_LAMP_SPRITE, false),
        effect = function(me: Object)
            local s = me.state :: MistState
            if me.phase_init == 0 then
                -- ROM 0x080CC81C: MistMan's Lamp (`08-0d`) already materialized on MegaMan's panel!
                me.timer = 0
                s.aborted = not h.user_panel_solid(me)
                s.ghost_count = 0
                s.spawned = 0
                if s.aborted then
                    h.end_navi(me)
                    return
                end
                h.dim_effect(me.pos, h.MIST_CLOUD_FX)
                local opp_side = bit32.bxor(me.alliance, 1)
                for _, opp in battle.alive_actors(opp_side) do
                    local offsets: { number } = { -me.facing, me.facing }
                    for _, dx in offsets do
                        local gx = opp.panel_x + dx
                        local gy = opp.panel_y
                        if field.valid(gx, gy) then
                            local p = field.panel(gx, gy)
                            if p and p.alliance == opp_side and field.check(gx, gy, h.SOLID_PANEL, h.OCCUPIED_PANEL) then
                                if s.ghost_count < 6 then
                                    s.ghost_count += 1
                                    s.ghost_x[s.ghost_count] = gx
                                    s.ghost_y[s.ghost_count] = gy
                                    s.tgt_x[s.ghost_count] = opp.panel_x
                                    s.tgt_y[s.ghost_count] = opp.panel_y
                                end
                            end
                        end
                    end
                end
                me.phase_init = 4
            end
            if me.timer >= 31 and (me.timer - 31) % 24 == 0 and s.spawned < s.ghost_count then
                s.spawned += 1
                local g = battle.spawn(MIST_GHOST_KIND)
                if g then
                    g.panel_x, g.panel_y = s.ghost_x[s.spawned], s.ghost_y[s.spawned]
                    g.alliance, g.flip = me.alliance, me.flip
                    g.run_while_dimmed = true
                    g:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    local gs = g.state :: MistGhostState
                    gs.target_x = s.tgt_x[s.spawned]
                    gs.target_y = s.tgt_y[s.spawned]
                end
            end
            local done_at = 31 + math.max(s.ghost_count, 1) * 24 + 12
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= done_at then
                h.end_navi(me)
            end
        end,
        leave = h.leave_alpha(31, 0),
    },
}

-- =============================================================================
-- 6. Roll (V1-V3, 0x0DB..0x0DD): A6BE Actor 0x04 (0x080B6A75) -> RollHeal 0x16.
--    Locks enemy strictly ahead with unoccupied front panel (skips straight to
--    sky-leap + heal if none!), flies in vertical arc (SFX 0x10C, 10-15 FX), strikes 3x
--    every 10f (`collision.piercing`), leaps into sky, warps MegaMan back in,
--    and heals owner 30/50/80 HP via `user:heal(amt, true)` (hooking AntiRecv!).
-- =============================================================================
type RollState = {
    hits: number,
    heal_hp: number,
    has_target: boolean,
    target_x: number,
    target_y: number,
    stand_x: number,
}

local ROLL_KIND = new.kind {
    id = "navis/roll-controller",
    pool = "effect",
    state = {
        hits = "u8",
        heal_hp = "u16",
        has_target = "bool",
        target_x = "u8",
        target_y = "u8",
        stand_x = "u8",
    },
    update = h.navi_phases {
        name = "Roll",
        user_returned = true,
        appear = h.appear_roll(),
        effect = function(me: Object)
            local s = me.state :: RollState
            if me.phase_init == 0 then
                me.timer = 0
                s.hits = 0
                s.has_target = false
                local opp_side = bit32.bxor(me.alliance, 1)
                for _, opp in battle.alive_actors(opp_side) do
                    local dx = (opp.panel_x - me.panel_x) * me.facing
                    local stand_x = opp.panel_x - me.facing
                    if dx > 0 and field.valid(stand_x, opp.panel_y) then
                        local user = me.related1 or battle.player(me.alliance)
                        local is_user_panel = user ~= nil and user.panel_x == stand_x and user.panel_y == opp.panel_y
                        if is_user_panel or field.check(stand_x, opp.panel_y, 0, h.OCCUPIED_PANEL) then
                            s.has_target = true
                            s.target_x, s.target_y, s.stand_x = opp.panel_x, opp.panel_y, stand_x
                            break
                        end
                    end
                end
                if not s.has_target then
                    h.end_navi(me)
                    return
                end
                h.set_navi_anim(me, 6)
                battle.play_sound(h.ROLL_FLY_SOUND)
                me.phase_init = 4
            end
            if me.timer < 14 then
                local frac = (me.timer + 1) / 14
                local arc_z = int.i32(math.floor(4 * frac * (1 - frac) * 0x38_0000))
                me.pos = Vec3.new(me.pos.x, me.pos.y, arc_z)
            elseif me.timer == 14 then
                h.move_navi(me, s.stand_x, s.target_y, 0)
                h.set_navi_anim(me, 4)
            end
            if me.timer >= 16 and (me.timer - 16) % 10 == 0 and s.hits < 3 then
                s.hits += 1
                h.set_navi_anim(me, 4)
                local cx, cy = field.center(s.target_x, s.target_y)
                h.dim_hitbox(me, {
                    panel_x = s.target_x,
                    panel_y = s.target_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.charged,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = if s.hits == 3 then 3 else 1,
                })
                h.dim_effect(Vec3.new(cx, cy, 0x10_0000), h.ROLL_ATTACK_FX)
                battle.play_sound(h.ROLL_FLY_SOUND)
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 48 then
                h.end_navi(me)
            end
        end,
        leave = h.roll_sky_heal_leave(function(me: Object): number
            return (me.state :: RollState).heal_hp
        end),
    },
}

local function roll_hook(heal_hp: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(ROLL_KIND, user, spec, true)
        if o then
            (o.state :: RollState).heal_hp = heal_hp
        end
        return o
    end
end

-- =============================================================================
-- 7. GutsMan (V1-V5, 0x0DE..0x0E2): A6BE Actor 0x0A (0x080B8EA5) -> GutsWave 0x1B (0x080D8AFD).
--    Drops from z=140 (`vz -= 0xAAAB`, aborts with `14-09` `anim 2` on hole!),
--    lands (`anim 4`, SFX `0x7E`, shake `(1,10)`), idles `16t`, winds up `anim 5` (`25t`),
--    slams ground: if `(panel_x + facing, panel_y)` is solid, shakes `(1,30)`, plays `0x7E`,
--    and spawns 3 overlapping `28t` `10-00` `anim 0` `GutsWave` chains on rows `1..3`
--    (`step_ticks` in `[10,12,14,16]`, silently cracking/breaking panels via `0x0800B568`,
--    `collision.thrown_piercing`, `sparks.shock`), holds fist-on-ground `54t`, stands up
--    (`anim 6`), waits for all 3 row chains to finish + `30t`, and warps out (`14-09` `anim 2`)!
-- =============================================================================
local GUTS_INTERVALS: { number } = { 10, 12, 14, 16 }

type GutsState = { vz: number, sub: number, waves_done: number }
type GutsWaveState = { tick: number, step_ticks: number, spawned_next: boolean }

local function silent_crack_panel(px: number, py: number)
    local p = field.panel(px, py)
    if not p or p.kind == "metal" then
        return
    end
    local f = field.flags(px, py)
    if not bit32.btest(f, h.SOLID_PANEL) then
        return
    end
    if not bit32.btest(f, 0x40) then
        field.overwrite(px, py, "cracked", nil)
    elseif not bit32.btest(f, h.OCCUPIED_PANEL) then
        field.overwrite(px, py, "broken", nil)
    end
end

local function notify_guts_wave_done(me: Object)
    local ctrl = me.related1
    if ctrl and ctrl.active then
        local cs = ctrl.state :: GutsState
        cs.waves_done = math.min(3, cs.waves_done + 1)
    end
end

local GUTS_WAVE_KIND: Kind
GUTS_WAVE_KIND = new.kind {
    id = "navis/gutsman-wave",
    pool = "attack",
    state = { tick = "u8", step_ticks = "u8", spawned_next = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                notify_guts_wave_done(me)
                me:free()
                return
            end
            local s = me.state :: GutsWaveState
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.SHOCKWAVE_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.tick = 0
            s.spawned_next = false
            battle.play_sound(h.SHOCKWAVE_SOUND)
            silent_crack_panel(me.panel_x, me.panel_y)
            if not me:create_collision() then
                notify_guts_wave_done(me)
                me:free()
                return
            end
            me:setup_collision(collision.thrown_piercing, collision.hits_navis, 3)
            me.collision.hits_while_dimmed = true
            me.collision:set_hit_effect(sparks.shock)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            local s = me.state :: GutsWaveState
            if battle.over() then
                c:set_region(nil)
                if not s.spawned_next then
                    notify_guts_wave_done(me)
                end
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            s.tick += 1
            if not s.spawned_next and s.tick == s.step_ticks then
                local nx = me.panel_x + me.facing
                if field.valid(nx, me.panel_y) and field.solid(nx, me.panel_y) then
                    local nw = battle.spawn(GUTS_WAVE_KIND)
                    if nw then
                        nw.panel_x, nw.panel_y = nx, me.panel_y
                        nw.alliance, nw.flip = me.alliance, me.flip
                        nw.run_while_dimmed = true
                        nw.related1 = me.related1
                        nw:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        ;(nw.state :: GutsWaveState).step_ticks = s.step_ticks
                        s.spawned_next = true
                    end
                end
            end
            if s.tick >= 28 then
                c:set_region(nil)
                if not s.spawned_next then
                    notify_guts_wave_done(me)
                end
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

local GUTSMAN_KIND = new.kind {
    id = "navis/gutsman-controller",
    pool = "effect",
    state = { vz = "i32", sub = "u8", waves_done = "u8" },
    update = h.navi_phases {
        name = "GutsMan",
        effect = function(me: Object)
            local s = me.state :: GutsState
            if me.phase_init == 0 then
                -- Drop from sky z=140 (`0x8C_0000`), ground shadow ON, no appear SFX.
                h.begin_navi(me, h.GUTSMAN_SPRITE, 3, false, true, true, 0x8C_0000)
                me.timer = 4
                s.vz = 0
                s.sub = 0
                s.waves_done = 3
                me.phase_init = 4
            elseif s.sub == 0 then
                if me.timer > 0 then
                    me.timer -= 1
                else
                    s.sub = 1
                end
            elseif s.sub == 1 then
                s.vz = int.i32(s.vz - 0xAAAB)
                local nz = int.i32(me.pos.z + s.vz)
                if nz <= 0 then
                    if not h.user_panel_solid(me) then
                        me.visible = false
                        h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x20_0000), h.GUTS_WARP_FX)
                        h.abort_navi(me)
                        return
                    end
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                    h.set_navi_anim(me, 4)
                    battle.play_sound(h.CRACK_SHOT_SOUND)
                    battle.shake_camera(1, 10)
                    me.timer = 3
                    s.sub = 2
                else
                    me.pos = Vec3.new(me.pos.x, me.pos.y, nz)
                end
            elseif s.sub == 2 then
                if me.timer > 0 then
                    me.timer -= 1
                else
                    h.set_navi_anim(me, 0)
                    me.timer = 15
                    s.sub = 3
                end
            elseif s.sub == 3 then
                if me.timer > 0 then
                    me.timer -= 1
                else
                    h.set_navi_anim(me, 5)
                    me.timer = 25
                    s.sub = 4
                end
            elseif s.sub == 4 then
                if me.timer > 0 then
                    me.timer -= 1
                else
                    -- ROM 0x080B9060..0x080B9148: front panel `(x + facing, y)` must be solid!
                    local start_x = me.panel_x + me.facing
                    if field.valid(start_x, me.panel_y) and field.solid(start_x, me.panel_y) then
                        s.waves_done = 0
                        battle.shake_camera(1, 30)
                        battle.play_sound(h.CRACK_SHOT_SOUND)
                        for row = 1, 3 do
                            local step_t = GUTS_INTERVALS[(battle.rng_positive() % 4) + 1]
                            if field.solid(start_x, row) then
                                local w = battle.spawn(GUTS_WAVE_KIND)
                                if w then
                                    w.panel_x, w.panel_y = start_x, row
                                    w.alliance, w.flip = me.alliance, me.flip
                                    w.run_while_dimmed = true
                                    w.related1 = me
                                    w:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                                    ;(w.state :: GutsWaveState).step_ticks = step_t
                                else
                                    s.waves_done += 1
                                end
                            else
                                s.waves_done += 1
                            end
                        end
                    end
                    -- Keep `anim 5` playing through its 24f fist-on-ground frames + 30f ground hold (`54t` total)!
                    me.timer = 53
                    s.sub = 5
                end
            elseif s.sub == 5 then
                if me.timer > 0 then
                    me.timer -= 1
                else
                    h.set_navi_anim(me, 6)
                    s.sub = 6
                end
            elseif s.sub == 6 then
                if s.waves_done >= 3 then
                    me.timer = 30
                    s.sub = 7
                end
            else
                if me.timer > 0 then
                    me.timer -= 1
                else
                    h.end_navi(me)
                    return
                end
            end
            me:update_sprite_while_dimmed()
        end,
        leave = h.leave_sky_puff(),
    },
}

-- =============================================================================
-- 8. BeastMan (V1-V5, 0x0ED..0x0F1): A6BE Actor 0x10 (0x080BADBC) -> BeastClaw 0x21 (0x080D9624).
--    Appears on MegaMan's panel (aborts immediately on hole!), crouches (`anim 3` 26f -> `anim 6` 8f),
--    warps out (`14-09` `anim 0`), and launches 3 continuous flying `08-01` strikes 11f apart
--    intersecting at `(user_x + 3*dir, user_y)`:
--      1. `mode = 1`: Diagonal-Down Claw (`08-01` `anim 9`, `with_sprite`, `hflip`, SFX `0xBD`),
--      2. `mode = 2`: Diagonal-Up Claw   (`08-01` `anim 9`, `with_sprite`, `hflip+vflip`, SFX `0xBD`),
--      3. `mode = 0`: Flying Head        (`08-01` `anim 8`, `ground` shadow, `hflip`, SFX `0x94`).
--    Each strike spawns with `14-09` `anim 5` portal, leaves `0x814A` blinking afterimages every 5f,
--    highlights crossed panels, stops on field obstacles (`0x30800000`) with `14-09` `anim 4`,
--    and deals extra hits when mashing A or B during panel transit!
-- =============================================================================
local BEAST_OBSTACLE_MASK = 0x30800000

type BeastState = { claws: number, claws_done: number }

type BeastClawState = {
    mode: number, -- 1=diag-down claw, 2=diag-up claw, 0=horiz flying head
    sub: number,
    trail_cd: number,
    last_px: number,
    last_py: number,
    vx: number,
    vy: number,
}

local function notify_beast_claw_done(me: Object)
    local ctrl = me.related1
    if ctrl and ctrl.active then
        local bs = ctrl.state :: BeastState
        bs.claws_done = math.min(3, bs.claws_done + 1)
    end
end

local BEAST_CLAW_KIND = new.kind {
    id = "navis/beastman-claw",
    pool = "attack",
    state = {
        mode = "u8",
        sub = "u8",
        trail_cd = "u8",
        last_px = "u8",
        last_py = "u8",
        vx = "i32",
        vy = "i32",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                notify_beast_claw_done(me)
                me:free()
                return
            end
            local s = me.state :: BeastClawState
            local dir = if me.alliance == 0 then 1 else -1
            local cx, cy = field.center(me.panel_x, me.panel_y)
            local sprite = me.sprite
            sprite:load(h.BEASTMAN_SPRITE)
            if s.mode == 0 then
                sprite.shadow = "ground"
                sprite:set_flip(bit32.bxor(me.alliance, 1))
                me.anim, me.anim_loaded = 8, 0xFF
                me.pos = Vec3.new(-140 * 0x10000 * dir, cy, 0)
                s.vx = 0x000A0000 * dir
                s.vy = 0
            elseif s.mode == 1 then
                sprite.shadow = "with_sprite"
                sprite:set_flip(bit32.bxor(me.alliance, 1))
                me.anim, me.anim_loaded = 9, 0xFF
                me.pos = Vec3.new(cx, int.i32(cy - 72 * 0x10000), 0)
                s.vx = 0x0008932E * dir
                s.vy = 0x0005251B
            else
                sprite.shadow = "with_sprite"
                sprite:set_flip(bit32.bxor(me.alliance, 3))
                me.anim, me.anim_loaded = 9, 0xFF
                me.pos = Vec3.new(cx, int.i32(cy + 72 * 0x10000), 0)
                s.vx = 0x0008932E * dir
                s.vy = -0x0005251B
            end
            me.visible = true
            h.dim_effect(me.pos, h.CLAW_IN_FX)
            s.sub = 0
            s.trail_cd = 0
            s.last_px, s.last_py = 0, 0
            battle.play_sound(if s.mode == 0 then h.BURST_SOUND else h.CLAW_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                notify_beast_claw_done(me)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: BeastClawState
            if s.sub == 0 then
                -- 2-tick portal intro before moving (`0x080D97A8`).
                local px, py = field.panel_at(me.pos.x, me.pos.y, me.alliance)
                if px >= 1 and px <= 6 and py >= 1 and py <= 3 then
                    field.highlight(px, py)
                end
                s.sub = 1
                me:update_sprite_while_dimmed()
                return
            end

            local dir = if me.alliance == 0 then 1 else -1
            local nx = int.i32(me.pos.x + s.vx)
            local ny = int.i32(me.pos.y + s.vy)
            me.pos = Vec3.new(nx, ny, 0)

            local px, py = field.panel_at(nx, ny, me.alliance)
            local in_bounds = px >= 1 and px <= 6 and py >= 1 and py <= 3
            local out_x = dir * nx >= 140 * 0x10000
            local out_y = (s.mode == 1 and ny >= 72 * 0x10000) or (s.mode == 2 and ny <= -24 * 0x10000)
            local blocked = in_bounds and bit32.btest(field.flags(px, py), BEAST_OBSTACLE_MASK)

            if out_x or out_y or blocked then
                h.dim_effect(me.pos, h.CLAW_OUT_FX)
                notify_beast_claw_done(me)
                me:free()
                return
            end

            s.trail_cd += 1
            if s.trail_cd >= 5 then
                s.trail_cd = 0
                local flip = if s.mode == 2 then bit32.bxor(me.alliance, 3) else bit32.bxor(me.alliance, 1)
                battle.afterimage(me, me.pos, {
                    sprite = h.BEASTMAN_SPRITE,
                    anim = me.anim,
                    flip = flip,
                    color_shader = 0x814A,
                    lifetime = 10,
                    shadow = if s.mode == 0 then "hidden" else "with_sprite",
                })
            end

            if in_bounds then
                field.highlight(px, py)
                local entered = (px ~= s.last_px or py ~= s.last_py)
                local mashed = false
                if not entered then
                    local user = me.related2
                    if user and (user:dimmed_pressed("a") or user:dimmed_pressed("b")) then
                        mashed = true
                    end
                end
                if entered or mashed then
                    s.last_px, s.last_py = px, py
                    me.panel_x, me.panel_y = px, py
                    h.dim_hitbox(me, {
                        panel_x = px,
                        panel_y = py,
                        element = 0,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.heavy,
                        target = collision.hits_navis,
                        self_type = collision.piercing,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                end
            else
                s.last_px, s.last_py = 0, 0
            end

            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local BEAST_MODES: { number } = { 1, 2, 0 }

local BEASTMAN_KIND = new.kind {
    id = "navis/beastman-controller",
    pool = "effect",
    state = { claws = "u8", claws_done = "u8" },
    update = h.navi_phases {
        name = "BeastMan",
        appear = h.appear_beastman(),
        effect = function(me: Object)
            local s = me.state :: BeastState
            if me.phase_init == 0 then
                h.set_navi_anim(me, 3)
                me.timer = 0
                s.claws = 0
                s.claws_done = 0
                me.phase_init = 4
            end
            local t = me.timer
            if t == 26 then
                h.set_navi_anim(me, 6)
            elseif t == 34 then
                h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), h.WARP_OUT_FX)
                me.visible = false
            end
            if (t == 38 or t == 49 or t == 60) and s.claws < 3 then
                s.claws += 1
                local c = battle.spawn(BEAST_CLAW_KIND)
                if c then
                    c.panel_x, c.panel_y = me.panel_x, me.panel_y
                    c.alliance, c.flip = me.alliance, me.flip
                    c.run_while_dimmed = true
                    c.related1 = me
                    c.related2 = me.related1 or battle.player(me.alliance)
                    c:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    ;(c.state :: BeastClawState).mode = BEAST_MODES[s.claws]
                else
                    s.claws_done += 1
                end
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
            me.timer = t + 1
            if (s.claws >= 3 and s.claws_done >= 3) or me.timer >= 140 then
                h.done_navi(me)
            end
        end,
    },
}

-- =============================================================================
-- 9. BubblMan (V1-V5, 0x0F2..0x0F6): A6BE Actor 0x14 (0x080BC241) -> BubblShot 0x28.
--    Fixed shot count = `6 / 7 / 8 / 9 / 10` (`tier + 6`, ZERO low-HP scaling!).
--    Fires horizontal straight-line BubblShot projectiles (`08-02` anim 22, 9 px/f)
--    down MegaMan's own row every 8f (`collision.piercing`, stops on first hit!).
-- =============================================================================
type BubblShotState = { hit_mod: number, tick: number }

local BUBBL_SHOT_KIND = new.kind {
    id = "navis/bubblman-shot",
    pool = "attack",
    state = { hit_mod = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.BUBBLMAN_SPRITE)
            sprite.shadow = "hidden"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 22, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            ;(me.state :: BubblShotState).tick = 0
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.piercing, collision.hits_navis, (me.state :: BubblShotState).hit_mod)
            me.collision.element = 2 -- aqua
            me.collision.hits_while_dimmed = true
            me.collision:set_hit_effect(sparks.aqua)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                battle.effect(me.pos, h.BUBBLE_FX)
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            local nx_pos = int.i32(p.x + 0x09_0000 * me.facing)
            me.pos = Vec3.new(nx_pos, p.y, p.z)
            me:set_panel_from_coordinates()
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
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

type BubbleState = { shots: number, total: number }

local BUBBLMAN_KIND = new.kind {
    id = "navis/bubblman-controller",
    pool = "effect",
    state = { shots = "u8", total = "u8" },
    update = h.navi_phases {
        name = "BubblMan",
        appear = h.appear_bubblman(),
        effect = function(me: Object)
            local s = me.state :: BubbleState
            if me.phase_init == 0 then
                h.set_navi_anim(me, 6)
                me.timer = 0
                s.shots = 0
                me.phase_init = 4
            end
            if me.timer % 8 == 0 and s.shots < s.total then
                s.shots += 1
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local shot = battle.spawn(BUBBL_SHOT_KIND)
                    if shot then
                        shot.panel_x, shot.panel_y = sx, me.panel_y
                        shot.alliance, shot.flip = me.alliance, me.flip
                        shot.element = 2
                        shot.run_while_dimmed = true
                        shot:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        ;(shot.state :: BubblShotState).hit_mod = if s.shots == s.total then 3 else 1
                    end
                end
                battle.play_sound(h.SPREADER_SOUND)
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= s.total * 8 + 20 then
                h.end_navi(me)
            end
        end,
        leave = h.leave_bubblman(),
    },
}

local function bubblman_hook(fixed_shots: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(BUBBLMAN_KIND, user, spec, true)
        if o then
            (o.state :: BubbleState).total = fixed_shots
        end
        return o
    end
end

local protoman_hook = h.simple_hook(PROTOMAN_KIND)
local bowlman_hook = h.simple_hook(BOWLMAN_KIND)
local mistman_hook = h.simple_hook(MISTMAN_KIND, true)
local gutsman_hook = h.simple_hook(GUTSMAN_KIND, true)
local beastman_hook = h.simple_hook(BEASTMAN_KIND)

return {
    -- FlashMan V1-V5 (0x0E8..0x0EC; Paralyze 90/140/190/190/190f)
    flashman = h.navi_chip({ "F" }, "elec", "elec", 50, 39, 2, flashman_hook(1)),
    flashmnv2 = h.navi_chip({ "F" }, "elec", "elec", 70, 59, 3, flashman_hook(2)),
    flashmnv3 = h.navi_chip({ "F" }, "elec", "elec", 90, 69, 4, flashman_hook(3)),
    flashmnv4 = h.navi_chip({ "F" }, "elec", "elec", 120, 79, 4, flashman_hook(4)),
    flashmnv5 = h.navi_chip({ "F" }, "elec", "elec", 150, 89, 4, flashman_hook(5), "giga"),
    -- PlantMan V1-V5 (0x0FC..0x100; Bind 120/180/240/240/240f)
    plantman = h.navi_chip({ "P" }, "wood", "wood", 20, 60, 2, plantman_hook(1)),
    plantmnv2 = h.navi_chip({ "P" }, "wood", "wood", 30, 65, 3, plantman_hook(2)),
    plantmnv3 = h.navi_chip({ "P" }, "wood", "wood", 40, 70, 4, plantman_hook(3)),
    plantmnv4 = h.navi_chip({ "P" }, "wood", "wood", 50, 75, 4, plantman_hook(4)),
    plantmnv5 = h.navi_chip({ "P" }, "wood", "wood", 60, 80, 4, plantman_hook(5), "giga"),
    -- ProtoMan V1-V5 (0x0E3..0x0E7)
    protoman = h.navi_chip({ "B" }, "null", "sword", 160, 68, 2, protoman_hook),
    protomnv2 = h.navi_chip({ "B" }, "null", "sword", 180, 76, 3, protoman_hook),
    protomnv3 = h.navi_chip({ "B" }, "null", "sword", 200, 82, 4, protoman_hook),
    protomnv4 = h.navi_chip({ "B" }, "null", "sword", 220, 90, 4, protoman_hook),
    protomnv5 = h.navi_chip({ "B" }, "null", "sword", 240, 98, 4, protoman_hook, "giga"),
    -- BowlMan V1-V5 (0x11F..0x123)
    bowlman = h.navi_chip({ "B" }, "null", "break", 100, 80, 2, bowlman_hook),
    bowlmanv2 = h.navi_chip({ "B" }, "null", "break", 120, 82, 3, bowlman_hook),
    bowlmanv3 = h.navi_chip({ "B" }, "null", "break", 140, 84, 4, bowlman_hook),
    bowlmanv4 = h.navi_chip({ "B" }, "null", "break", 160, 86, 4, bowlman_hook),
    bowlmanv5 = h.navi_chip({ "B" }, "null", "break", 180, 88, 4, bowlman_hook, "giga"),
    -- MistMan V1-V5 (0x11A..0x11E)
    mistman = h.navi_chip({ "M" }, "null", "null", 90, 68, 2, mistman_hook),
    mistmanv2 = h.navi_chip({ "M" }, "null", "null", 110, 71, 3, mistman_hook),
    mistmanv3 = h.navi_chip({ "M" }, "null", "null", 130, 74, 4, mistman_hook),
    mistmanv4 = h.navi_chip({ "M" }, "null", "null", 150, 77, 4, mistman_hook),
    mistmanv5 = h.navi_chip({ "M" }, "null", "null", 170, 80, 4, mistman_hook, "giga"),
    -- Roll V1-V3 (0x0DB..0x0DD; A6BE 0x080B6F0C [15,25,40]*2 -> 30/50/80 HP heal)
    roll = h.navi_chip({ "R" }, "null", "recovery", 20, 10, 2, roll_hook(30)),
    rollv2 = h.navi_chip({ "R" }, "null", "recovery", 30, 22, 3, roll_hook(50)),
    rollv3 = h.navi_chip({ "R" }, "null", "recovery", 40, 34, 4, roll_hook(80)),
    -- GutsMan V1-V5 (0x0DE..0x0E2)
    gutsman = h.navi_chip({ "G" }, "null", "break", 50, 15, 2, gutsman_hook),
    gutsmanv2 = h.navi_chip({ "G" }, "null", "break", 70, 41, 3, gutsman_hook),
    gutsmanv3 = h.navi_chip({ "G" }, "null", "break", 90, 57, 4, gutsman_hook),
    gutsmanv4 = h.navi_chip({ "G" }, "null", "break", 100, 63, 4, gutsman_hook),
    gutsmanv5 = h.navi_chip({ "G" }, "null", "break", 120, 79, 4, gutsman_hook, "giga"),
    -- BeastMan V1-V5 (0x0ED..0x0F1)
    beastman = h.navi_chip({ "B" }, "null", "sword", 40, 38, 2, beastman_hook),
    beastmnv2 = h.navi_chip({ "B" }, "null", "sword", 50, 60, 3, beastman_hook),
    beastmnv3 = h.navi_chip({ "B" }, "null", "sword", 60, 68, 4, beastman_hook),
    beastmnv4 = h.navi_chip({ "B" }, "null", "sword", 70, 76, 4, beastman_hook),
    beastmnv5 = h.navi_chip({ "B" }, "null", "sword", 80, 84, 4, beastman_hook, "giga"),
    -- BubblMan V1-V5 (0x0F2..0x0F6; fixed 6/7/8/9/10 shots, zero HP scaling!)
    bubblman = h.navi_chip({ "B" }, "aqua", "aqua", 20, 50, 2, bubblman_hook(6)),
    bubblmnv2 = h.navi_chip({ "B" }, "aqua", "aqua", 20, 62, 3, bubblman_hook(7)),
    bubblmnv3 = h.navi_chip({ "B" }, "aqua", "aqua", 20, 74, 4, bubblman_hook(8)),
    bubblmnv4 = h.navi_chip({ "B" }, "aqua", "aqua", 20, 80, 4, bubblman_hook(9)),
    bubblmnv5 = h.navi_chip({ "B" }, "aqua", "aqua", 20, 86, 4, bubblman_hook(10), "giga"),
}
