--!strict
-- EXE3 Navi Chips Part 1 (43 chips, ROM-verified against A6BE `bn3.gba`):
--   FlashMan V1-V5, PlantMan V1-V5, ProtoMan V1-V5, BowlMan V1-V5, MistMan V1-V5,
--   Roll V1-V3, GutsMan V1-V5, BeastMan V1-V5, BubblMan V1-V5.

local collision = require("../../rules/collision")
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

local FLASHMAN_TARGET = new.collision {
    side0 = 0x05000000,
    side1 = 0x0a000000,
    row_offset = 0x0,
}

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
                    z = 0,
                    region = regions.field,
                    hit_effect = sparks.elec,
                    target = FLASHMAN_TARGET,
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
        local o = h.spawn_controller(FLASHMAN_KIND, user, spec)
        if o then
            (o.state :: TierState).tier = tier
        end
        return o
    end
end

-- =============================================================================
-- 2. PlantMan (V1-V5, 0x0FC..0x100): A6BE Actor 0x2E (0x080C2388) + Effect 0x17 (0x080EF730).
--    Checks user solid panel, strikes ALL solid enemy-area panels 3 times
--    every 15f (`t = 39, 54, 69`) with `THROWN_PIERCING_BREAK` (`row 0x1A`) & `hit_mod = 0`
--    (NO mercy flash -> 3x combo!), `10-2e` (`rope-vine`) wrap on enemy bodies at `t = 24`
--    + SFX `0xFF`, and tier-scaled Paralyze (`120 / 180 / 240 / 240 / 240f`) on hit 3.
-- =============================================================================
local PLANT_BIND: { Status } = {
    statuses.paralyze,
    statuses.paralyze_180,
    statuses.paralyze_240,
    statuses.paralyze_240,
    statuses.paralyze_240,
}

type PlantVineState = { phase: number }

local PLANT_VINE_WRAP_KIND = new.kind {
    id = "navis/plantman-vine-wrap",
    pool = "effect",
    state = { phase = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.ROPE_VINE_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.timer = 34
            ;(me.state :: PlantVineState).phase = 0
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local s = me.state :: PlantVineState
            me.timer -= 1
            if me.timer == 0 then
                if s.phase == 0 then
                    s.phase = 1
                    me.anim, me.anim_loaded = 1, 0xFF
                    me.timer = 11
                elseif s.phase == 1 then
                    s.phase = 2
                    me.anim, me.anim_loaded = 2, 0xFF
                    me.timer = 22
                else
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            me:update_sprite_while_dimmed()
        else
            me:free()
        end
    end,
}

type PlantBindVisualState = { phase: number, tick: number }
local WOOD_VINES_SPRITE = asset.sprite("wood-vines")

local PLANT_WRAP_KIND = new.kind {
    id = "navis/plantman-wood-vines",
    pool = "effect",
    state = { phase = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local target = me.related1
        local bound = target ~= nil and target.active and target.has_collision and target:status("paralyzed")
        if l == "init" then
            if battle.over() or not bound then
                me:free()
                return
            end
            local sp = me.sprite
            sp:load(WOOD_VINES_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            me.pos = (target :: Object).pos
            me.visible = true
            local s = me.state :: PlantBindVisualState
            s.phase = 0
            s.tick = 0
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() or target == nil or not target.active then
                me.visible = false
                me:free()
                return
            end
            local s = me.state :: PlantBindVisualState
            me.pos = target.pos
            s.tick += 1
            if s.phase == 0 then
                if not target.has_collision or not target:status("paralyzed") then
                    s.phase = 2
                    s.tick = 0
                    me.anim, me.anim_loaded = 2, 0xFF
                elseif s.tick >= 27 then
                    s.phase = 1
                    s.tick = 0
                    me.anim, me.anim_loaded = 1, 0xFF
                end
            elseif s.phase == 1 then
                if not target.has_collision or not target:status("paralyzed") then
                    s.phase = 2
                    s.tick = 0
                    me.anim, me.anim_loaded = 2, 0xFF
                end
            else
                if s.tick >= 19 then
                    me.visible = false
                    me:free()
                    return
                end
            end
            me:update_sprite()
        else
            me:free()
        end
    end,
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
                me.timer = 0
                s.hits = 0
                me.phase_init = 4
            end
            local t = me.timer
            if t == 24 then
                h.set_navi_anim(me, 5)
                -- ROM 0x080C24BA..0x080C24E4: play SFX 0xFF if any solid enemy-area panel exists,
                -- and spawn `10-2e` (`Effect 0x17`) on each solid enemy-area panel occupied by an enemy!
                local opp_side = bit32.bxor(me.alliance, 1)
                local target_mask = h.ENEMY_ACTOR_AND_OBJECT_MASK[me.alliance]
                local any_solid = false
                for y = 1, 3 do
                    for x = 1, 6 do
                        local p = field.panel(x, y)
                        if p and p.alliance == opp_side and field.solid(x, y) then
                            any_solid = true
                            if bit32.btest(field.flags(x, y), target_mask) then
                                local v = battle.spawn(PLANT_VINE_WRAP_KIND)
                                if v then
                                    v.panel_x, v.panel_y = x, y
                                    v.alliance = me.alliance
                                    v.run_while_dimmed = true
                                end
                            end
                        end
                    end
                end
                if any_solid then
                    battle.play_sound(h.VINES_SOUND)
                end
            end
            if t == 70 then
                local opp_side = bit32.bxor(me.alliance, 1)
                local wrapped: { [Object]: boolean } = {}
                for _, actor in battle.alive_actors(opp_side) do
                    if not wrapped[actor] and actor.has_collision and actor:status("paralyzed") then
                        wrapped[actor] = true
                        local w = battle.spawn(PLANT_WRAP_KIND, actor.pos)
                        if w then
                            w.related1 = actor
                            w.alliance = me.alliance
                            w.run_while_dimmed = true
                        end
                    end
                end
                local opp_p = battle.player(opp_side)
                if opp_p and not wrapped[opp_p] and opp_p.has_collision and opp_p:status("paralyzed") then
                    local w = battle.spawn(PLANT_WRAP_KIND, opp_p.pos)
                    if w then
                        w.related1 = opp_p
                        w.alliance = me.alliance
                        w.run_while_dimmed = true
                    end
                end
            end
            if (t == 39 or t == 54 or t == 69) and s.hits < 3 then
                s.hits += 1
                local last = s.hits == 3
                -- ROM 0x080C24E6..0x080C253C: 3 hits (`[r5,#0x22]` = 2, 1, 0), regions 0x88/0x87,
                -- `0x1A130688` (`row 0x1A` = `collision.thrown_break`, `sparks.wood`), `hit_mod = 0`!
                local solid_other = if me.alliance == 0 then regions.field_solid_right else regions.field_solid_left
                h.dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 4,
                    z = 0x10_0000,
                    region = solid_other,
                    hit_effect = sparks.wood,
                    target = collision.hits_navis,
                    self_type = collision.thrown_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 0,
                    status = if last then (PLANT_BIND[s.tier] or statuses.paralyze) else nil,
                })
            end
            me:update_sprite_while_dimmed()
            me.timer = t + 1
            if me.timer >= 84 then
                h.end_navi(me)
            end
        end,
        leave = h.leave_shader_alpha(5, 0),
    },
}

local function plantman_hook(tier: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = h.spawn_controller(PLANTMAN_KIND, user, spec)
        if o then
            (o.state :: PlantState).tier = tier
        end
        return o
    end
end

-- =============================================================================
-- 3. ProtoMan (V1-V5, 0x0E3..0x0E7): A6BE Actor 0x5A (0x080D18F0..0x080D1D28).
--    Queues ALL live opponent actors whose front panel `(ox - facing, oy)` is valid,
--    solid & free of enemy bodies/obstacles (allowing user's vanished panel).
--    Warps to each target sequentially (`anim 3` 1t + `0xA8` -> `anim 4` 1t ->
--    `anim 5` 24t + `0x75`, slashing at +12t with `piercing_slash`, `hit_effect = nil`,
--    and `0c-0c` `sword-slash` at `+44px, z=0`), then warps out directly from the last panel!
-- =============================================================================
type ProtoState = {
    count: number,
    idx: number,
    stand_xs: { number },
    stand_ys: { number },
}

local PROTOMAN_KIND = new.kind {
    id = "navis/protoman-controller",
    pool = "effect",
    state = {
        count = "u8",
        idx = "u8",
        stand_xs = "u8[3]",
        stand_ys = "u8[3]",
    },
    update = h.navi_phases {
        name = "ProtoMan",
        appear = h.appear_beam(h.PROTOMAN_SPRITE, 30, 4),
        effect = function(me: Object)
            local s = me.state :: ProtoState
            if me.phase_init == 0 then
                s.count = 0
                s.idx = 1
                local forbid = h.ENEMY_OR_OBJECT_MASK[me.alliance]
                for _, opp in battle.alive_actors(bit32.bxor(me.alliance, 1)) do
                    if s.count < 3 then
                        local ox, oy = field.panel_at(opp.pos.x, opp.pos.y, opp.alliance)
                        if not field.valid(ox, oy) then
                            ox, oy = opp.panel_x, opp.panel_y
                        end
                        local sx = ox - me.facing
                        if field.valid(sx, oy) and field.check(sx, oy, h.SOLID_PANEL, forbid) then
                            s.count += 1
                            s.stand_xs[s.count] = sx
                            s.stand_ys[s.count] = oy
                        end
                    end
                end
                if s.count == 0 then
                    h.end_navi(me)
                    return
                end
                me.timer = 0
                me.phase_init = 4
            end
            local t = me.timer
            if t == 0 then
                battle.play_sound(h.WARP_SOUND)
                h.set_navi_anim(me, 3)
                h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), h.WARP_OUT_FX)
            elseif t == 1 then
                h.move_navi(me, s.stand_xs[s.idx], s.stand_ys[s.idx])
                h.set_navi_anim(me, 4)
                h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), h.WARP_IN_FX)
            elseif t == 2 then
                h.set_navi_anim(me, 5)
                battle.play_sound(h.SWORD_SOUND)
            elseif t == 14 then
                local tx = me.panel_x + me.facing
                local ty = me.panel_y
                if field.valid(tx, ty) then
                    -- ROM 0x080D1ADC: `0x2B2CFE04` -> `regions.wide`, `0xFE` (`hit_effect = nil`), `piercing_slash`, `hit_mod = 3`!
                    h.dim_hitbox(me, {
                        panel_x = tx,
                        panel_y = ty,
                        element = 0,
                        z = 0x20_0000,
                        region = regions.wide,
                        hit_effect = nil,
                        target = collision.hits_navis,
                        self_type = collision.slash,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                end
                -- ROM 0x080D1AFC: `0c-0c` `anim 0` (`15t`) at `(pos.x + 0x2C * facing, pos.y, 0)`!
                h.dim_effect(Vec3.new(int.i32(me.pos.x + 0x2C_0000 * me.facing), me.pos.y, 0), h.SLASH_FX, me.alliance)
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
            if t >= 26 then
                if s.idx < s.count then
                    s.idx += 1
                    me.timer = 0
                else
                    h.end_navi(me)
                end
            else
                me.timer = t + 1
            end
        end,
        leave = h.leave_beam(3, 15),
    },
}

-- =============================================================================
-- 4. BowlMan (V1-V5, 0x11F..0x123): A3XE `bn3b` Actor 0x52 (`0x080CDEB0`)
--    + Flying Pin `0x89` (`0x080E84AC`) + Standing Pin `0x8A` (`0x080E86E4`)
--    + Bowling Ball `0x8B` (`0x080E8A18`).
--    Checks user solid panel at end of APPEAR (`38t`, `with_sprite`), spawns all
--    Standing Pins (`anim 9` 31t `0x93` -> `anim 10` 9t `0x11D` -> `anim 11`) at `t = 0`
--    on consecutive solid unoccupied panels ahead on BowlMan's row, winds up `anim 6`
--    (`11t` with `anim 13` ball in hand) -> `anim 7` (`100t`, `anim 14` 10t -> `anim 15`
--    `7 px/f` rolling ball + `0x135`, `piercing_break`, stopped by holes), launching each
--    struck pin as a `42t` parabolic `thrown_piercing` (`50` fixed dmg, `z < 25px` active)
--    Flying Pin onto a random enemy-occupied panel ahead (or off-grid `(7, 2)` / `(0, 2)`)!
-- =============================================================================
local function bowl_grid_center(gx: number, gy: number): (number, number)
    local cx_clamped = math.clamp(gx, 1, 6)
    local cy_clamped = math.clamp(gy, 1, 3)
    local cx, cy = field.center(cx_clamped, cy_clamped)
    return int.i32(cx + (gx - cx_clamped) * 0x28_0000), cy
end

type FlyPinState = {
    vx: number,
    vy: number,
    vz: number,
    target_px: number,
    target_py: number,
    ticks_left: number,
    landed: boolean,
}

local BOWL_FLY_PIN_KIND = new.kind {
    id = "navis/bowlman-fly-pin",
    pool = "attack",
    state = {
        vx = "i32",
        vy = "i32",
        vz = "i32",
        target_px = "u8",
        target_py = "u8",
        ticks_left = "u8",
        landed = "bool",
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
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 12, 0xFF
            local start_x, start_y = bowl_grid_center(me.panel_x, me.panel_y)
            local end_x, end_y = bowl_grid_center(s.target_px, s.target_py)
            -- ROM 0x080E8514: `vz0 = 0x04_0000`, `gz = -0x3000` -> `T = 42` (`0x2A`) flight steps!
            local flight_ticks = 42
            s.vx = int.i32((end_x - start_x) // flight_ticks)
            s.vy = int.i32((end_y - start_y) // flight_ticks)
            s.vz = 0x04_0000
            s.ticks_left = flight_ticks
            s.landed = false
            me.pos = Vec3.new(start_x, start_y, 0)
            me:set_damage_word(50)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.thrown, collision.hits_navis, 3)
            me.collision.hits_while_dimmed = true
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(h.BOWL_STRIKE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            local s = me.state :: FlyPinState
            if battle.over() or (not s.landed and c.hit_flags ~= 0) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if s.landed then
                -- ROM 0x080E868C: 20-tick ground blink (`lsr #2` bit 2 = `& 4`) before disappearing.
                c:set_region(nil)
                me.visible = bit32.btest(s.ticks_left, 4)
                if s.ticks_left <= 1 then
                    me.visible = false
                    c:present()
                    me:set_lifecycle("destroy")
                    return
                end
                s.ticks_left -= 1
                c:present()
                if me.visible then
                    me:update_sprite_while_dimmed()
                end
                return
            end
            local nz = int.i32(me.pos.z + s.vz)
            s.vz = int.i32(s.vz - 0x3000)
            local nx = int.i32(me.pos.x + s.vx)
            local ny = int.i32(me.pos.y + s.vy)
            me.pos = Vec3.new(nx, ny, math.max(0, nz))
            if s.target_px >= 1 and s.target_px <= 6 and s.target_py >= 1 and s.target_py <= 3 then
                field.highlight(s.target_px, s.target_py)
            end
            if s.ticks_left == 0 then
                c:set_region(nil)
                local tx, ty = s.target_px, s.target_py
                if not field.valid(tx, ty) or not field.solid(tx, ty) then
                    h.dim_effect(Vec3.new(nx, ny, 0), h.CLAW_OUT_FX)
                    me.visible = false
                    c:present()
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x, me.panel_y = tx, ty
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                s.landed = true
                s.ticks_left = 20
                c:present()
                me:update_sprite_while_dimmed()
                return
            end
            s.ticks_left -= 1
            local px, py = field.panel_at(nx, ny, me.alliance)
            -- ROM 0x080E860C: collision active ONLY while `z < 25px` (`0x19_0000`)!
            if me.pos.z < 0x19_0000 and px >= 1 and px <= 6 and py >= 1 and py <= 3 then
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

type BowlPinState = { sub: number, timer: number, struck: boolean }

local function launch_flying_pin_from(pin: Object)
    -- ROM 0x080E8960: pick a random opponent-body panel at or ahead of `pin.panel_x`,
    -- or off-grid `(7, 2)` (Side 0) / `(0, 2)` (Side 1) if none exist!
    local dir = if pin.alliance == 0 then 1 else -1
    local opp_body = h.OPP_BODY_MASK[pin.alliance]
    local candidates: { number } = {}
    local x = pin.panel_x
    while x >= 1 and x <= 6 do
        for y = 1, 3 do
            if bit32.btest(field.flags(x, y), opp_body) then
                table.insert(candidates, bit32.bor(x, bit32.lshift(y, 4)))
            end
        end
        x += dir
    end
    local tx: number
    local ty: number
    if #candidates > 0 then
        local pick = candidates[(battle.rng_positive() % #candidates) + 1]
        tx = bit32.band(pick, 7)
        ty = bit32.rshift(pick, 4)
    else
        tx = if pin.alliance == 0 then 7 else 0
        ty = 2
    end
    local fp = battle.spawn(BOWL_FLY_PIN_KIND)
    if fp then
        fp.panel_x, fp.panel_y = pin.panel_x, pin.panel_y
        fp.alliance = pin.alliance
        fp.run_while_dimmed = true
        local fps = fp.state :: FlyPinState
        fps.target_px = tx
        fps.target_py = ty
    end
end

local BOWL_PIN_KIND = new.kind {
    id = "navis/bowlman-pin",
    pool = "attack",
    state = { sub = "u8", timer = "u8", struck = "bool" },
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
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 9, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local s = me.state :: BowlPinState
            s.sub = 0
            s.timer = 30
            s.struck = false
            battle.play_sound(h.FADE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local s = me.state :: BowlPinState
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            if s.struck then
                launch_flying_pin_from(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if not field.solid(me.panel_x, me.panel_y) then
                h.dim_effect(me.pos, h.CLAW_OUT_FX)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.sub == 0 then
                if s.timer > 0 then
                    s.timer -= 1
                else
                    s.sub = 1
                    s.timer = 8
                    me.anim, me.anim_loaded = 10, 0xFF
                    battle.play_sound(h.BOWL_PIN_SOUND)
                end
            elseif s.sub == 1 then
                if s.timer > 0 then
                    s.timer -= 1
                else
                    s.sub = 2
                    me.anim, me.anim_loaded = 11, 0xFF
                end
            elseif s.sub == 2 then
                local ctrl = me.related1
                if not ctrl or not ctrl.active or ctrl.action ~= 0x14 then
                    s.sub = 3
                    s.timer = 20
                end
            else
                -- ROM 0x080E88DC: 20t blink-out (`lsr #2`) if left unhit when BowlMan finishes.
                me.visible = bit32.btest(s.timer, 4)
                if s.timer <= 1 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                s.timer -= 1
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
        else
            me:destroy()
        end
    end,
}

type BowlState = {
    ball_released: boolean,
    pin_count: number,
    pin_xs: { number },
}

type BowlBallState = {
    sub: number,
    timer: number,
    last_px: number,
}

local BOWL_BALL_KIND = new.kind {
    id = "navis/bowlman-ball",
    pool = "attack",
    state = { sub = "u8", timer = "u8", last_px = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: BowlBallState
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.BOWLMAN_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 13, 0xFF
            local bx, by = bowl_grid_center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(bx, by, 0)
            s.sub = 0
            s.timer = 0
            s.last_px = 0xFF
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.breaking, collision.hits_navis, 3)
            me.collision.hits_while_dimmed = true
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(nil)
            me.collision:present()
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
            local s = me.state :: BowlBallState
            local ctrl = me.related1
            if s.sub == 0 then
                if ctrl and ctrl.active and (ctrl.state :: BowlState).ball_released then
                    s.sub = 1
                    s.timer = 9
                    me.anim, me.anim_loaded = 14, 0xFF
                end
                c:set_region(nil)
                c:present()
                me:update_sprite_while_dimmed()
                return
            elseif s.sub == 1 then
                if s.timer > 0 then
                    s.timer -= 1
                    c:set_region(nil)
                    c:present()
                    me:update_sprite_while_dimmed()
                    return
                end
                -- ROM 0x080E8B98: switch to ground rolling ball (`anim 15`), `ground` shadow, SFX `0x135`!
                s.sub = 2
                me.anim, me.anim_loaded = 15, 0xFF
                me.sprite.shadow = "ground"
                battle.play_sound(h.BOWL_ROLL_SOUND)
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local dir = if me.alliance == 0 then 1 else -1
            local nx = int.i32(me.pos.x + 0x07_0000 * dir)
            me.pos = Vec3.new(nx, me.pos.y, 0)
            local px, py = field.panel_at(nx, me.pos.y, me.alliance)
            if math.abs(nx // 0x10000) >= 140 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if not field.valid(px, py) or not field.solid(px, py) then
                h.dim_effect(me.pos, h.CLAW_OUT_FX)
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.panel_x, me.panel_y = px, py
            c.panel_x, c.panel_y = px, py
            if px ~= s.last_px then
                s.last_px = px
                c:set_region(regions.single)
                -- Strike any standing pin on `(px, py)` (`0x080E879C`)!
                for _, obj in battle.objects_of(BOWL_PIN_KIND) do
                    if obj.alliance == me.alliance and obj.panel_x == px and obj.panel_y == py then
                        local ps = obj.state :: BowlPinState
                        ps.struck = true
                    end
                end
            end
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local BOWLMAN_KIND = new.kind {
    id = "navis/bowlman-controller",
    pool = "effect",
    state = {
        ball_released = "bool",
        pin_count = "u8",
        pin_xs = "u8[6]",
    },
    update = h.navi_phases {
        name = "BowlMan",
        appear = h.appear_alpha(h.BOWLMAN_SPRITE, false),
        effect = function(me: Object)
            local s = me.state :: BowlState
            if me.phase_init == 0 then
                if not h.user_panel_solid(me) then
                    h.end_navi(me)
                    return
                end
                me.timer = 0
                s.ball_released = false
                s.pin_count = 0
                -- ROM 0x080CE10C: spawn ALL standing pins at `t = 0` along BowlMan's row until hole/occupied!
                local x = me.panel_x + me.facing
                while field.valid(x, me.panel_y) do
                    if not field.check(x, me.panel_y, h.SOLID_PANEL, h.OCCUPIED_PANEL) then
                        break
                    end
                    s.pin_count += 1
                    s.pin_xs[s.pin_count] = x
                    local pin = battle.spawn(BOWL_PIN_KIND)
                    if pin then
                        pin.panel_x, pin.panel_y = x, me.panel_y
                        pin.alliance = me.alliance
                        pin.related1 = me
                        pin.run_while_dimmed = true
                    end
                    x += me.facing
                end
                me.phase_init = 4
            end
            local t = me.timer
            if t == 61 then
                -- ROM 0x080CE00C: `anim = 6` (`11t`) + spawn ball in BowlMan's hand (`anim 13`)!
                h.set_navi_anim(me, 6)
                local ball = battle.spawn(BOWL_BALL_KIND)
                if ball then
                    ball.panel_x, ball.panel_y = me.panel_x + me.facing, me.panel_y
                    ball.alliance, ball.flip = me.alliance, me.flip
                    ball.related1 = me
                    ball.run_while_dimmed = true
                    ball:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                end
            elseif t == 72 then
                -- ROM 0x080CE048: `anim = 7` (`100t`) + signal ball release (`[ball+#0x6] = 1`)!
                h.set_navi_anim(me, 7)
                s.ball_released = true
            end
            me:update_sprite_while_dimmed()
            me.timer = t + 1
            if me.timer >= 172 then
                h.end_navi(me)
            end
        end,
        leave = h.leave_alpha(31, 0),
    },
}

-- =============================================================================
-- 5. MistMan (V1-V5, 0x11A..0x11E): A3XE `bn3b` Actor 0x4E (`0x080CC8E0`)
--    + MistMan Ghost `0x85` (`0x080E7BAC`).
--    Checks user solid panel at end of APPEAR (`38t`, `08-0d` `with_sprite`),
--    puffs `10-49` cloud at Lamp (`t = 0`), and at `t = 30` (`0x080CCB0C`) spawns ALL
--    `10-49` clouds simultaneously (Pass 1: front `ex - dir`; Pass 2: back `ex + dir`,
--    scanning `y = 3..1, x = 6..1` on solid unoccupied enemy-owned panels).
--    Ghosts emerge sequentially (`active_idx`), re-verifying an adjacent enemy is still
--    alive (`-dir` then `+dir`, puffing out if gone), playing `0xB6` (`anim 3` 22t) ->
--    `0x7F` (`anim 4` 22t, `piercing` + `sparks.heavy` + `hit_mod = 3` at `+4t` while
--    unlocking the next ghost!) -> `anim 5` (`10t`) -> `14-02` puff!
-- =============================================================================
type MistState = {
    ghost_count: number,
    active_idx: number,
    finish_wait: number,
}

type MistGhostState = {
    idx: number,
    sub: number,
    timer: number,
    attack_dx: number,
}

local MIST_LAMP_FX = new.effect { sprite = asset.sprite("blindness"), anim = 2, palette = 0, steps = 37 }

local MIST_GHOST_KIND = new.kind {
    id = "navis/mistman-ghost",
    pool = "attack",
    state = { idx = "u8", sub = "u8", timer = "u8", attack_dx = "i8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.MIST_CLOUD_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local s = me.state :: MistGhostState
            s.sub = 0
            s.timer = 10
            s.attack_dx = 0
            battle.play_sound(h.ARRIVE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: MistGhostState
            local ctrl = me.related1
            if s.sub == 0 then
                if s.timer > 0 then
                    s.timer -= 1
                else
                    s.sub = 1
                end
            elseif s.sub == 1 then
                local active_idx = if ctrl and ctrl.active then (ctrl.state :: MistState).active_idx else 0xFF
                if active_idx >= s.idx then
                    -- ROM 0x080E7C94..0x080E7D2C: check `-facing` first, then `+facing` for a live enemy body!
                    local dir = if me.alliance == 0 then 1 else -1
                    local opp_body = h.OPP_BODY_MASK[me.alliance]
                    local dx1 = -dir
                    local dx2 = dir
                    local chosen_dx = 0
                    if field.valid(me.panel_x + dx1, me.panel_y) and bit32.btest(field.flags(me.panel_x + dx1, me.panel_y), opp_body) then
                        chosen_dx = dx1
                    elseif field.valid(me.panel_x + dx2, me.panel_y) and bit32.btest(field.flags(me.panel_x + dx2, me.panel_y), opp_body) then
                        chosen_dx = dx2
                    end
                    if chosen_dx == 0 then
                        h.dim_effect(me.pos, h.CLAW_OUT_FX)
                        if ctrl and ctrl.active then
                            (ctrl.state :: MistState).active_idx += 1
                        end
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    s.attack_dx = chosen_dx
                    local sprite = me.sprite
                    sprite:load(h.MISTMAN_SPRITE)
                    sprite.shadow = "with_sprite"
                    sprite:set_flip(if chosen_dx > 0 then 1 else 0)
                    me.anim, me.anim_loaded = 3, 0xFF
                    s.sub = 2
                    s.timer = 0
                end
            elseif s.sub == 2 then
                -- ROM 0x080E7D3C: play `0xB6` on tick 0 of `22t` (`21..0`) `anim 3` emerge!
                if s.timer == 0 then
                    battle.play_sound(h.ARRIVE_SOUND)
                    s.timer = 21
                    s.sub = 3
                end
            elseif s.sub == 3 then
                if s.timer > 0 then
                    s.timer -= 1
                else
                    -- ROM 0x080E7D62: `anim 4` (`22t`: `21..0`) + SFX `0x7F` (`MIST_STRIKE_SOUND`)!
                    me.anim, me.anim_loaded = 4, 0xFF
                    battle.play_sound(h.MIST_STRIKE_SOUND)
                    s.timer = 21
                    s.sub = 4
                end
            elseif s.sub == 4 then
                if s.timer == 17 then
                    -- ROM 0x080E7D80: `0x12130901` (`regions.single`, `sparks.heavy` `0x09`, `collision.piercing`), `z=0`, `hit_mod=3`!
                    local tx = me.panel_x + s.attack_dx
                    local ty = me.panel_y
                    if field.valid(tx, ty) then
                        h.dim_hitbox(me, {
                            panel_x = tx,
                            panel_y = ty,
                            element = 0,
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.heavy,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                    end
                    if ctrl and ctrl.active then
                        (ctrl.state :: MistState).active_idx += 1
                    end
                end
                if s.timer > 0 then
                    s.timer -= 1
                else
                    -- ROM 0x080E7DBC: `anim 5` (`10t`: `9..0`) -> `14-09 anim 4` vanish FX!
                    me.anim, me.anim_loaded = 5, 0xFF
                    s.timer = 9
                    s.sub = 5
                end
            else
                if s.timer > 0 then
                    s.timer -= 1
                else
                    h.dim_effect(me.pos, h.CLAW_OUT_FX)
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

local MISTMAN_KIND = new.kind {
    id = "navis/mistman-controller",
    pool = "effect",
    state = {
        ghost_count = "u8",
        active_idx = "u8",
        finish_wait = "u8",
    },
    update = h.navi_phases {
        name = "MistMan",
        appear = h.appear_alpha(h.MISTMAN_LAMP_SPRITE, false),
        effect = function(me: Object)
            local s = me.state :: MistState
            if me.phase_init == 0 then
                if not h.user_panel_solid(me) then
                    h.end_navi(me)
                    return
                end
                me.timer = 0
                s.ghost_count = 0
                s.active_idx = 0
                s.finish_wait = 0
                h.dim_effect(me.pos, MIST_LAMP_FX, bit32.bxor(me.alliance, 1))
                me.phase_init = 4
            end
            local t = me.timer
            if t < 30 then
                me.timer = t + 1
                me:update_sprite_while_dimmed()
                return
            elseif t == 30 then
                -- ROM 0x080CCB0C: scan `y = 3..1, x = 6..1` for opponent bodies;
                -- Pass 1 spawns clouds at `ex - facing`, Pass 2 at `ex + facing`!
                local opp_side = bit32.bxor(me.alliance, 1)
                local opp_body = h.OPP_BODY_MASK[me.alliance]
                local enemies: { number } = {}
                for y = 3, 1, -1 do
                    for x = 6, 1, -1 do
                        if not (x == me.panel_x and y == me.panel_y) and bit32.btest(field.flags(x, y), opp_body) then
                            table.insert(enemies, bit32.bor(x, bit32.lshift(y, 4)))
                        end
                    end
                end
                local claimed = 0
                local offsets: { number } = { -me.facing, me.facing }
                for _, dx in offsets do
                    for _, packed in enemies do
                        local gx = bit32.band(packed, 7) + dx
                        local gy = bit32.rshift(packed, 4)
                        if field.valid(gx, gy) then
                            local bit_idx = (gy - 1) * 6 + (gx - 1)
                            local mask = bit32.lshift(1, bit_idx)
                            if not bit32.btest(claimed, mask) then
                                local p = field.panel(gx, gy)
                                if p and p.alliance == opp_side and field.check(gx, gy, h.SOLID_PANEL, h.OCCUPIED_PANEL) then
                                    claimed = bit32.bor(claimed, mask)
                                    local g = battle.spawn(MIST_GHOST_KIND)
                                    if g then
                                        g.panel_x, g.panel_y = gx, gy
                                        g.alliance = me.alliance
                                        g.related1 = me
                                        g.run_while_dimmed = true
                                        g:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                                        ;(g.state :: MistGhostState).idx = s.ghost_count
                                        s.ghost_count += 1
                                    end
                                end
                            end
                        end
                    end
                end
                me.timer = 31
                me:update_sprite_while_dimmed()
                return
            end
            -- ROM 0x080CCA46: wait until `active_idx >= ghost_count`, then 2-tick post-wait -> LEAVE!
            if s.active_idx >= s.ghost_count then
                if s.finish_wait == 0 then
                    s.finish_wait = 1
                else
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
-- 6. Roll (V1-V3, 0x0DB..0x0DD): A6BE Actor #0x04 (`0x080B6A74`) -> RollHeart `#0x16` (`0x080D8180`).
--    Sky-teleports in front of nearest enemy ahead (`37t` invisible sparkle arc),
--    whips 3 times (`anim 3` wind-up + `anim 4` 24f uninterrupted + `anim 5` retract,
--    `collision.attack`, `hit_mod = 3`, `sparks.roll`), sky-leaps out, recalls MegaMan,
--    and drops `10-16` heart from `z = 160` healing fixed 30 / 50 / 80 HP (`0x080ADA0C`).
-- =============================================================================
local ROLL_KIND = h.make_roll_controller("navis/roll-controller", "Roll", false, 1, 30)

local function roll_hook(heal_hp: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = h.spawn_controller(ROLL_KIND, user, spec)
        if o then
            (o.state :: { heal_hp: number }).heal_hp = heal_hp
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
            me:setup_collision(collision.thrown, collision.hits_navis, 3)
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
                        self_type = collision.attack,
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
-- 9. BubblMan (V1-V5, 0x0F2..0x0F6): A6BE Actor 0x14 (`0x080BC240`) -> BubblShot `0x28` (`0x080DACBC`).
--    Fixed shot count = `6 / 7 / 8 / 9 / 10` (`tier + 6`, ZERO low-HP scaling, ZERO hole check!).
--    Holds `anim 5` `22t` (`33t` total after emerge), fires horizontal `BubblShot`s (`08-02` `anim 22`,
--    `z = 7px`, `9 px/f`, `collision.piercing`, `hit_mod = 3` on ALL shots, highlights panel under shot,
--    stops on first hit) on a `9t` cadence (`t=0` `anim 6`, `t=2` spawn + `0x7D`), then `21t` `anim 5` -> leave!
-- =============================================================================
local BUBBL_SHOT_KIND = new.kind {
    id = "navis/bubblman-shot",
    pool = "attack",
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
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 22, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x07_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision.element = 2 -- aqua
            me.collision.hits_while_dimmed = true
            me.collision:set_hit_effect(sparks.aqua)
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            battle.play_sound(h.SPREADER_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local dir = if me.alliance == 0 then 1 else -1
            local p = me.pos
            local nx_pos = int.i32(p.x + 0x09_0000 * dir)
            me.pos = Vec3.new(nx_pos, p.y, p.z)
            local px, py = field.panel_at(nx_pos, p.y, me.alliance)
            if not field.valid(px, py) or math.abs(nx_pos // 0x10000) > 120 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            me.panel_x, me.panel_y = px, py
            c.panel_x, c.panel_y = px, py
            c:set_region(regions.single)
            field.highlight(px, py)
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type BubbleState = { sub: number, shots_left: number, total: number }

local BUBBLMAN_KIND = new.kind {
    id = "navis/bubblman-controller",
    pool = "effect",
    state = { sub = "u8", shots_left = "u8", total = "u8" },
    update = h.navi_phases {
        name = "BubblMan",
        appear = h.appear_bubblman(),
        effect = function(me: Object)
            local s = me.state :: BubbleState
            if me.phase_init == 0 then
                s.sub = 0
                s.shots_left = s.total
                me.timer = 21
                me.phase_init = 4
            end
            if s.sub == 0 then
                -- ROM 0x080BC3BC..0x080BC3DE: `22t` pre-fire settle in `anim 5` (`33t` total after pop).
                if me.timer > 0 then
                    me.timer -= 1
                else
                    s.sub = 1
                    me.timer = 0
                end
            elseif s.sub == 1 then
                -- ROM 0x080BC3E0..0x080BC44C: `9t` firing cadence (`0..8`), spawning shot at `t == 2`!
                if me.timer == 0 then
                    h.set_navi_anim(me, 6)
                elseif me.timer == 2 then
                    local sx = me.panel_x + me.facing
                    if field.valid(sx, me.panel_y) then
                        local shot = battle.spawn(BUBBL_SHOT_KIND)
                        if shot then
                            shot.panel_x, shot.panel_y = sx, me.panel_y
                            shot.alliance, shot.flip = me.alliance, me.flip
                            shot.element = 2
                            shot.run_while_dimmed = true
                            shot:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        end
                    end
                end
                if me.timer < 8 then
                    me.timer += 1
                else
                    s.shots_left -= 1
                    if s.shots_left > 0 then
                        me.timer = 0
                    else
                        h.set_navi_anim(me, 5)
                        me.timer = 20
                        s.sub = 2
                    end
                end
            else
                -- ROM 0x080BC44E..0x080BC474: `21t` (`20..0`) post-fire settle in `anim 5` -> LEAVE!
                if me.timer > 0 then
                    me.timer -= 1
                else
                    h.end_navi(me)
                    return
                end
            end
            me:update_sprite_while_dimmed()
        end,
        leave = h.leave_bubblman(),
    },
}

local function bubblman_hook(fixed_shots: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = h.spawn_controller(BUBBLMAN_KIND, user, spec)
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
