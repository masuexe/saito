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

type TierState = { tier: number, aborted: boolean }

local FLASHMAN_KIND = new.kind {
    id = "navis/flashman-controller",
    pool = "effect",
    state = { tier = "u8", aborted = "bool" },
    update = h.navi_phases {
        name = "FlashMan",
        effect = function(me: Object)
            local s = me.state :: TierState
            if me.phase_init == 0 then
                h.begin_navi(me, h.FLASHMAN_SPRITE, 0, false, true)
                me.timer = 0
                s.aborted = not h.user_panel_solid(me)
                me.phase_init = 4
            end
            if s.aborted then
                if me.timer >= 12 then
                    h.end_navi(me)
                    return
                end
            else
                if me.timer == 14 then
                    h.set_navi_anim(me, 6)
                elseif me.timer == 37 then
                    battle.palette_flash(1, 24, true, true)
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
                elseif me.timer == 55 then
                    h.set_navi_anim(me, 7)
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 72 then
                h.end_navi(me)
            end
        end,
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

type PlantState = { tier: number, hits: number, aborted: boolean }

local PLANTMAN_KIND = new.kind {
    id = "navis/plantman-controller",
    pool = "effect",
    state = { tier = "u8", hits = "u8", aborted = "bool" },
    update = h.navi_phases {
        name = "PlantMan",
        effect = function(me: Object)
            local s = me.state :: PlantState
            if me.phase_init == 0 then
                h.begin_navi(me, h.PLANTMAN_SPRITE, 0, false, true)
                me.timer = 0
                s.hits = 0
                s.aborted = not h.user_panel_solid(me)
                me.phase_init = 4
            end
            if s.aborted then
                if me.timer >= 12 then
                    h.end_navi(me)
                    return
                end
            else
                if me.timer == 10 then
                    h.set_navi_anim(me, 3)
                    battle.play_sound(h.VINES_SOUND)
                elseif me.timer == 20 then
                    h.set_navi_anim(me, 5)
                end
                if me.timer >= 18 and (me.timer - 18) % 15 == 0 and s.hits < 4 then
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
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 78 then
                h.end_navi(me)
            end
        end,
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
type ProtoState = { target_x: number, target_y: number, stand_x: number, aborted: boolean }

local PROTOMAN_KIND = new.kind {
    id = "navis/protoman-controller",
    pool = "effect",
    state = { target_x = "u8", target_y = "u8", stand_x = "u8", aborted = "bool" },
    update = h.navi_phases {
        name = "ProtoMan",
        effect = function(me: Object)
            local s = me.state :: ProtoState
            if me.phase_init == 0 then
                h.begin_navi(me, h.PROTOMAN_SPRITE, 0, false, true)
                me.timer = 0
                local tx, ty = h.enemy_target(me.alliance)
                local stand_x = tx - me.facing
                s.target_x, s.target_y, s.stand_x = tx, ty, stand_x
                -- ROM 0x080D1CA4: landing panel in front of opponent must be valid, solid & unoccupied (or user's own panel)!
                local user = me.related1 or battle.player(me.alliance)
                local is_user_panel = user ~= nil and user.panel_x == stand_x and user.panel_y == ty
                local can_stand = field.valid(stand_x, ty)
                    and field.solid(stand_x, ty)
                    and (is_user_panel or field.check(stand_x, ty, h.SOLID_PANEL, h.OCCUPIED_PANEL))
                s.aborted = not can_stand
                me.phase_init = 4
            end
            if s.aborted then
                if me.timer >= 14 then
                    h.end_navi(me)
                    return
                end
            else
                if me.timer == 8 then
                    h.set_navi_anim(me, 3)
                    battle.effect(me.pos, h.WARP_OUT_FX)
                    battle.play_sound(h.WARP_SOUND)
                elseif me.timer == 12 then
                    h.move_navi(me, s.stand_x, s.target_y)
                    battle.effect(me.pos, h.WARP_IN_FX)
                    h.set_navi_anim(me, 5)
                elseif me.timer == 20 then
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
                    battle.effect(Vec3.new(cx, cy, 0x10_0000), h.SLASH_FX, me.alliance)
                    battle.play_sound(h.SWORD_SOUND)
                elseif me.timer == 38 then
                    h.set_navi_anim(me, 3)
                    battle.effect(me.pos, h.WARP_OUT_FX)
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 48 then
                h.end_navi(me)
            end
        end,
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
        effect = function(me: Object)
            local s = me.state :: BowlState
            if me.phase_init == 0 then
                h.begin_navi(me, h.BOWLMAN_SPRITE, 0, false, true)
                me.timer = 0
                s.aborted = not h.user_panel_solid(me)
                s.pin_count = 0
                s.pins_placed = 0
                s.ball_launched = false
                s.ball_step = 0
                if not s.aborted then
                    local x = me.panel_x + me.facing
                    while field.valid(x, me.panel_y) do
                        if not field.check(x, me.panel_y, h.SOLID_PANEL, h.OCCUPIED_PANEL) then
                            break
                        end
                        s.pin_count += 1
                        s.pin_xs[s.pin_count] = x
                        x += me.facing
                    end
                end
                me.phase_init = 4
            end
            if s.aborted then
                if me.timer >= 14 then
                    h.end_navi(me)
                    return
                end
            else
                if me.timer == 8 then
                    h.set_navi_anim(me, 6)
                end
                local roll_start = 12 + s.pin_count * 4
                -- Set pins sequentially every 4f along BowlMan's row.
                if me.timer >= 10 and (me.timer - 10) % 4 == 0 and s.pins_placed < s.pin_count then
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
                if me.timer == roll_start and not s.ball_launched then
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
                local finish_at = roll_start + math.max(s.pin_count, 1) * 6 + 26
                if me.timer >= finish_at then
                    -- Dismiss any lingering standing pin visuals cleanly.
                    h.end_navi(me)
                    return
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 110 then
                h.end_navi(me)
            end
        end,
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
        effect = function(me: Object)
            local s = me.state :: MistState
            if me.phase_init == 0 then
                -- ROM 0x080CC81C: summon MistMan's Lamp (`08-0d`) on MegaMan's panel!
                h.begin_navi(me, h.MISTMAN_LAMP_SPRITE, 0, false, true)
                me.timer = 0
                s.aborted = not h.user_panel_solid(me)
                s.ghost_count = 0
                s.spawned = 0
                if not s.aborted then
                    battle.effect(me.pos, h.MIST_CLOUD_FX)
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
                end
                me.phase_init = 4
            end
            if s.aborted then
                if me.timer >= 14 then
                    h.end_navi(me)
                    return
                end
            else
                if me.timer >= 12 and (me.timer - 12) % 24 == 0 and s.spawned < s.ghost_count then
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
                local done_at = 12 + math.max(s.ghost_count, 1) * 24 + 12
                if me.timer >= done_at then
                    h.end_navi(me)
                    return
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 160 then
                h.end_navi(me)
            end
        end,
    },
}

-- =============================================================================
-- 6. Roll (V1-V3, 0x0DB..0x0DD): A6BE Actor 0x04 (0x080B6A75) -> RollHeal 0x16.
--    Locks enemy strictly ahead with unoccupied front panel (skips straight to
--    heal if none!), flies in vertical arc (SFX 0x10C, 10-15 FX), strikes 3x
--    every 10f (`collision.piercing`), then heals owner 30/50/80 HP via
--    `user:heal(amt, true)` AFTER attacking (properly hooking AntiRecv!).
-- =============================================================================
type RollState = {
    hits: number,
    heal_hp: number,
    healed: boolean,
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
        healed = "bool",
        has_target = "bool",
        target_x = "u8",
        target_y = "u8",
        stand_x = "u8",
    },
    update = h.navi_phases {
        name = "Roll",
        effect = function(me: Object)
            local s = me.state :: RollState
            if me.phase_init == 0 then
                h.begin_navi(me, h.ROLL_SPRITE, 0, true, true)
                me.timer = 0
                s.hits = 0
                s.healed = false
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
                me.phase_init = 4
            end
            if s.has_target then
                if me.timer == 8 then
                    h.set_navi_anim(me, 6)
                    battle.play_sound(h.ROLL_FLY_SOUND)
                elseif me.timer > 8 and me.timer < 14 then
                    local z = (me.timer - 8) * 0x14_0000
                    me.pos = Vec3.new(me.pos.x, me.pos.y, z)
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
                    battle.effect(Vec3.new(cx, cy, 0x10_0000), h.ROLL_ATTACK_FX)
                    battle.play_sound(h.ROLL_FLY_SOUND)
                end
                if me.timer == 44 and not s.healed then
                    s.healed = true
                    local user = me.related1 or battle.player(me.alliance)
                    if user and not user:status("dead") then
                        h.move_navi(me, user.panel_x, user.panel_y, 0)
                        h.set_navi_anim(me, 5)
                        user:heal(s.heal_hp, true)
                    end
                end
                me:update_sprite_while_dimmed()
                me.timer += 1
                if me.timer >= 60 then
                    h.end_navi(me)
                end
            else
                -- No valid target ahead: skip directly to healing!
                if me.timer == 14 and not s.healed then
                    s.healed = true
                    local user = me.related1 or battle.player(me.alliance)
                    if user and not user:status("dead") then
                        h.set_navi_anim(me, 5)
                        user:heal(s.heal_hp, true)
                    end
                end
                me:update_sprite_while_dimmed()
                me.timer += 1
                if me.timer >= 30 then
                    h.end_navi(me)
                end
            end
        end,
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
-- 7. GutsMan (V1-V5, 0x0DE..0x0E2): A6BE Actor 0x0A (0x080B8EA5) -> GutsWave 0x1B.
--    Drops from z=140 (aborts on hole!), slams ground (SFX 0x7E); if panel
--    directly ahead is solid, spawns 3 traveling GutsWave shockwaves (`10-00`,
--    SFX 0x7A, random interval [10,12,14,16]f/panel) on rows 1..3 cracking
--    every panel crossed and stopping on holes!
-- =============================================================================
local GUTS_INTERVALS: { number } = { 10, 12, 14, 16 }

type GutsWaveState = { tick: number, step_ticks: number }

local GUTS_WAVE_KIND = new.kind {
    id = "navis/gutsman-wave",
    pool = "attack",
    state = { tick = "u8", step_ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.SHOCKWAVE_SPRITE)
            sprite.shadow = "hidden"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 2, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            ;(me.state :: GutsWaveState).tick = 0
            battle.play_sound(h.SHOCKWAVE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GutsWaveState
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
                field.crack(me.panel_x, me.panel_y)
                battle.effect(me.pos, h.IMPACT_FX)
            end
            s.tick += 1
            if s.tick >= s.step_ticks then
                s.tick = 0
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) or not field.solid(nx, me.panel_y) then
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
                battle.play_sound(h.SHOCKWAVE_SOUND)
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type GutsState = { aborted: boolean, landed: boolean, fired: boolean }

local GUTSMAN_KIND = new.kind {
    id = "navis/gutsman-controller",
    pool = "effect",
    state = { aborted = "bool", landed = "bool", fired = "bool" },
    update = h.navi_phases {
        name = "GutsMan",
        effect = function(me: Object)
            local s = me.state :: GutsState
            if me.phase_init == 0 then
                -- Drop from sky z=140 (`0x8C_0000`), shadow ON, no appear SFX.
                h.begin_navi(me, h.GUTSMAN_SPRITE, 3, false, true, true, 0x8C_0000)
                me.timer = 0
                s.aborted = not h.user_panel_solid(me)
                s.landed = false
                s.fired = false
                me.phase_init = 4
            end
            if not s.landed then
                local nz = math.max(0, int.i32(me.pos.z - 0x0E_0000))
                me.pos = Vec3.new(me.pos.x, me.pos.y, nz)
                if nz == 0 then
                    s.landed = true
                    if s.aborted then
                        battle.effect(me.pos, h.PUFF_FX)
                        h.end_navi(me)
                        return
                    end
                    h.set_navi_anim(me, 4)
                    battle.play_sound(h.CRACK_SHOT_SOUND)
                    battle.shake_camera(2, 10)
                end
            else
                if me.timer == 18 then
                    h.set_navi_anim(me, 5)
                elseif me.timer == 26 and not s.fired then
                    s.fired = true
                    h.set_navi_anim(me, 6)
                    battle.play_sound(h.CRACK_SHOT_SOUND)
                    battle.shake_camera(3, 18)
                    -- ROM 0x080B9148: front panel (x+dir, y) must be solid for waves to spawn!
                    local start_x = me.panel_x + me.facing
                    if field.valid(start_x, me.panel_y) and field.solid(start_x, me.panel_y) then
                        for row = 1, 3 do
                            if field.solid(start_x, row) then
                                local w = battle.spawn(GUTS_WAVE_KIND)
                                if w then
                                    w.panel_x, w.panel_y = start_x, row
                                    w.alliance, w.flip = me.alliance, me.flip
                                    w.run_while_dimmed = true
                                    w:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                                    ;(w.state :: GutsWaveState).step_ticks = GUTS_INTERVALS[(battle.rng_positive() % 4) + 1]
                                end
                            end
                        end
                    end
                elseif me.timer == 88 then
                    h.set_navi_anim(me, 3)
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 96 then
                h.end_navi(me)
            end
        end,
    },
}

-- =============================================================================
-- 8. BeastMan (V1-V5, 0x0ED..0x0F1): A6BE Actor 0x10 (0x080BADBD) -> BeastClaw 0x21.
--    Stays on MegaMan's panel (aborts if hole!), then launches 3 BeastClaw
--    sweeps (10f apart) intersecting at FIXED focal panel `(user_x + 3*dir, user_y)`:
--      Claw 1: diagonal-down (SFX 0xBD), Claw 2: diagonal-up (SFX 0xBD),
--      Claw 3: horizontal straight (SFX 0x94).
--    Uses non-sword `collision.piercing` (NOT `collision.slash`)!
-- =============================================================================
type BeastClawState = {
    mode: number, -- 1=diag-down, 2=diag-up, 3=horiz
    step: number,
    tick: number,
    focal_x: number,
    focal_y: number,
}

local function claw_panel(s: BeastClawState, dir: number): (number, number)
    local k = s.step -- 0, 1, 2 (or 0..3 for horiz)
    if s.mode == 1 then
        return s.focal_x + (k - 1) * dir, s.focal_y + (k - 1)
    elseif s.mode == 2 then
        return s.focal_x + (k - 1) * dir, s.focal_y - (k - 1)
    else
        return s.focal_x + (k - 2) * dir, s.focal_y
    end
end

local BEAST_CLAW_KIND = new.kind {
    id = "navis/beastman-claw",
    pool = "attack",
    state = { mode = "u8", step = "u8", tick = "u8", focal_x = "i8", focal_y = "i8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: BeastClawState
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.BEASTMAN_SPRITE)
            sprite.shadow = "hidden"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = if s.mode == 3 then 8 else 9, 0xFF
            s.step = 0
            s.tick = 0
            battle.play_sound(if s.mode == 3 then h.BURST_SOUND else h.CLAW_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: BeastClawState
            local max_steps = if s.mode == 3 then 4 else 3
            if s.tick == 0 then
                local px, py = claw_panel(s, me.facing)
                if field.valid(px, py) then
                    me.panel_x, me.panel_y = px, py
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
                    h.dim_hitbox(me, {
                        panel_x = px,
                        panel_y = py,
                        element = 0,
                        z = 0x10_0000,
                        region = regions.single,
                        hit_effect = sparks.heavy,
                        target = collision.hits_navis,
                        self_type = collision.piercing,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = if s.mode == 3 then 3 else 1,
                    })
                    battle.effect(me.pos, h.BEAST_CLAW_FX, bit32.bxor(me.alliance, 1))
                end
            end
            s.tick += 1
            if s.tick >= 4 then
                s.tick = 0
                s.step += 1
                if s.step >= max_steps then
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

type BeastState = { aborted: boolean, claws: number, focal_x: number, focal_y: number }

local BEASTMAN_KIND = new.kind {
    id = "navis/beastman-controller",
    pool = "effect",
    state = { aborted = "bool", claws = "u8", focal_x = "i8", focal_y = "i8" },
    update = h.navi_phases {
        name = "BeastMan",
        effect = function(me: Object)
            local s = me.state :: BeastState
            if me.phase_init == 0 then
                h.begin_navi(me, h.BEASTMAN_SPRITE, 0, false, true)
                me.timer = 0
                s.aborted = not h.user_panel_solid(me)
                s.claws = 0
                s.focal_x = me.panel_x + me.facing * 3
                s.focal_y = me.panel_y
                me.phase_init = 4
            end
            if s.aborted then
                if me.timer >= 14 then
                    h.end_navi(me)
                    return
                end
            else
                if me.timer == 8 then
                    h.set_navi_anim(me, 3)
                elseif me.timer == 14 then
                    h.set_navi_anim(me, 6)
                elseif me.timer == 18 then
                    me.visible = false
                end
                if me.timer >= 18 and (me.timer - 18) % 10 == 0 and s.claws < 3 then
                    s.claws += 1
                    local c = battle.spawn(BEAST_CLAW_KIND)
                    if c then
                        c.panel_x, c.panel_y = me.panel_x, me.panel_y
                        c.alliance, c.flip = me.alliance, me.flip
                        c.run_while_dimmed = true
                        c:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        local cs = c.state :: BeastClawState
                        cs.mode = s.claws
                        cs.focal_x = s.focal_x
                        cs.focal_y = s.focal_y
                    end
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 60 then
                h.end_navi(me)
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
        effect = function(me: Object)
            local s = me.state :: BubbleState
            if me.phase_init == 0 then
                h.begin_navi(me, h.BUBBLMAN_SPRITE, 5, false, true, true)
                battle.play_sound(h.BUBBLE_EMERGE_SOUND)
                me.timer = 0
                s.shots = 0
                me.phase_init = 4
            end
            if me.timer == 10 then
                h.set_navi_anim(me, 6)
            end
            if me.timer >= 14 and (me.timer - 14) % 8 == 0 and s.shots < s.total then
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
            if me.timer == s.total * 8 + 16 then
                h.set_navi_anim(me, 5)
                battle.play_sound(h.BUBBLE_POP_SOUND)
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= s.total * 8 + 34 then
                h.end_navi(me)
            end
        end,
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
