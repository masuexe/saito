--!strict
-- EXE2 Mega Navi Chips Part 1 (`ChipTable[194..=223]`, 30 chips across 10 families).
-- Verified instruction-by-instruction against `AE2E` (`bn2.gba`).

local h = require("./helpers")
local statuses = require("../../rules/status")

local SPR, FX, SFX = h.SPR, h.FX, h.SFX
local collision, regions, sparks = h.collision, h.regions, h.sparks

-- =============================================================================
-- 1. Roll / RollV2 / RollV3 (194..196):
--    AE2E `Dim 0x0A` (`0x080C3C80`) + `Atk 0x38` (`0x080AC938`) + `Eff 0x1E` (`0x080BC9A8`):
--    - Steps 1 panel at a time (`0xA8`) to unoccupied front panel `(ex - dir, ey)` not behind Roll.
--    - Deals `60/80/100` Null ONCE (`1x`, non-Invis-piercing) on tick 1 + 9 cosmetic 0-dmg spark ticks.
--    - If no valid front panel exists, skips whip AND STILL heals!
--    - Drops `"10-2f"` heart (`z = 160 -> 0` at `-4` px/f) healing `30 / 50 / 80` HP (`AddActorHP`, no AntiRecv).
-- =============================================================================
local ROLL_HEART_KIND = new.kind {
    id = "navis/roll-heart",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.roll_heart)
            sp.shadow = "with_sprite"
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0xA0_0000)
            me.timer = 40
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local p = me.pos
            local nz = math.max(0, int.i32(p.z - 0x04_0000))
            me.pos = Vec3.new(p.x, p.y, nz)
            me.timer -= 1
            if me.timer <= 0 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type RollState = {
    heal_hp: number,
    phase: number,
    sub: number,
    tx: number,
    ty: number,
    whip_ticks: number,
}

local function find_roll_front_panel(me: Object): (number, number)
    local side = me.alliance
    local opp_side = bit32.bxor(side, 1)
    local dir = if side == 0 then 1 else -1
    local best_x = 0
    local best_y = 0
    for _, opp in battle.alive_actors(opp_side) do
        local fx = opp.panel_x - dir
        local fy = opp.panel_y
        local not_behind = if side == 0 then fx >= me.panel_x else fx <= me.panel_x
        if not_behind and h.panel_free_for_navi(me, fx, fy, false) then
            if best_x == 0 then
                best_x, best_y = fx, fy
            else
                local closer = if side == 0 then fx < best_x else fx > best_x
                local same_col_better_row = fx == best_x
                    and (
                        math.abs(fy - me.panel_y) < math.abs(best_y - me.panel_y)
                        or (math.abs(fy - me.panel_y) == math.abs(best_y - me.panel_y) and fy < best_y)
                    )
                if closer or same_col_better_row then
                    best_x, best_y = fx, fy
                end
            end
        end
    end
    return best_x, best_y
end

local ROLL_CTRL = new.kind {
    id = "navis/roll-controller",
    pool = "effect",
    state = { heal_hp = "u16", phase = "u8", sub = "u8", tx = "u8", ty = "u8", whip_ticks = "u8" },
    update = h.navi_phases {
        name = "Roll",
        -- AE2E `DimChip0A` (`0x080C3C80`, `sub=0..2`) + `Atk38_RollWhip` (`0x080AC938`):
        -- Appear: `anim 2` (3f warp-in + `SFX 0xDE`) -> `anim 0` (30f idle standoff).
        appear = function(me: Object): boolean
            if me.phase_init == 0 then
                h.begin_navi(me, SPR.roll, true, "ground", SFX.navi_appear)
                me.anim, me.anim_loaded = 2, 0xFF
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
        leave = function(_me: Object): boolean
            return true
        end,
        effect = function(me: Object)
            local s = me.state :: RollState
            local dir = if me.alliance == 0 then 1 else -1
            if me.phase_init == 0 then
                local tx, ty = find_roll_front_panel(me)
                s.tx, s.ty = tx, ty
                s.whip_ticks = 0
                s.sub = 0
                if tx == 0 then
                    -- No valid front panel: `anim 6` (10f warp-out) -> wait 30f -> restore user & heal!
                    s.phase = 3
                    me.anim, me.anim_loaded = 6, 0xFF
                    me.timer = 10
                elseif tx == me.panel_x and ty == me.panel_y then
                    -- Already in front of target: `anim 3` (10f windup) -> `anim 4` (60f whip).
                    s.phase = 1
                    me.anim, me.anim_loaded = 3, 0xFF
                    me.timer = 10
                else
                    -- Panel-by-panel warp hops (`0x080ACA60..0x080ACABE`, `0x080ACCDC`):
                    -- `anim 1` (3f warp-out + `SFX 0xA8`) -> move `(dx, dy)` -> `anim 2` (3f warp-in) -> `anim 0` (1f).
                    s.phase = 0
                    s.sub = 0
                    me.anim, me.anim_loaded = 1, 0xFF
                    battle.play_sound(SFX.warp)
                    me.timer = 3
                end
                me.phase_init = 4
                me:update_sprite_while_dimmed()
                return
            end

            if s.phase == 0 then
                me.timer -= 1
                if me.timer <= 0 then
                    if s.sub == 0 then
                        local dx = if s.tx > me.panel_x then 1 elseif s.tx < me.panel_x then -1 else 0
                        local dy = if s.ty > me.panel_y then 1 elseif s.ty < me.panel_y then -1 else 0
                        h.move_navi(me, me.panel_x + dx, me.panel_y + dy)
                        me.anim, me.anim_loaded = 2, 0xFF
                        s.sub = 1
                        me.timer = 3
                    elseif s.sub == 1 then
                        me.anim, me.anim_loaded = 0, 0xFF
                        if me.panel_x == s.tx and me.panel_y == s.ty then
                            s.phase = 1
                            s.sub = 0
                            me.anim, me.anim_loaded = 3, 0xFF
                            me.timer = 10
                        else
                            s.sub = 2
                            me.timer = 1
                        end
                    else
                        me.anim, me.anim_loaded = 1, 0xFF
                        battle.play_sound(SFX.warp)
                        s.sub = 0
                        me.timer = 3
                    end
                end
            elseif s.phase == 1 then
                me.timer -= 1
                if me.timer <= 0 then
                    s.phase = 2
                    me.anim, me.anim_loaded = 4, 0xFF
                    s.whip_ticks = 0
                    me.timer = 1
                end
            elseif s.phase == 2 then
                me.timer -= 1
                if me.timer <= 0 then
                    s.whip_ticks += 1
                    local hx = me.panel_x + dir
                    local hy = me.panel_y
                    if field.valid(hx, hy) then
                        local first = s.whip_ticks == 1
                        h.dim_hitbox(me, {
                            panel_x = hx,
                            panel_y = hy,
                            element = 0,
                            z = 0x20_0000,
                            region = regions.single,
                            hit_effect = sparks.breaking,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = if first then me.damage else 0,
                            stamina = if first then me.stamina else 0,
                            hit_mod = if first then 3 else 0,
                        })
                    end
                    if s.whip_ticks >= 10 then
                        -- `anim 5` (11f retract + 15f hold) -> `anim 6` (10f warp-out)
                        s.phase = 3
                        s.sub = 0
                        me.anim, me.anim_loaded = 5, 0xFF
                        me.timer = 26
                    else
                        me.timer = 6
                    end
                end
            elseif s.phase == 3 then
                me.timer -= 1
                if me.timer <= 0 then
                    if s.sub == 0 and me.anim == 5 then
                        me.anim, me.anim_loaded = 6, 0xFF
                        s.sub = 1
                        me.timer = 10
                    else
                        me.visible = false
                        s.phase = 4
                        me.timer = 30
                    end
                end
            elseif s.phase == 4 then
                me.timer -= 1
                if me.timer <= 0 then
                    local user = me.related1 or battle.player(me.alliance)
                    if user and not user:status("dead") then
                        dimming.show_user(user)
                        local heart = battle.spawn(ROLL_HEART_KIND)
                        if heart then
                            heart.panel_x, heart.panel_y = user.panel_x, user.panel_y
                            heart.alliance = me.alliance
                            heart.run_while_dimmed = true
                        end
                    end
                    s.phase = 5
                    me.timer = 40
                end
            elseif s.phase == 5 then
                me.timer -= 1
                if me.timer <= 0 then
                    local user = me.related1 or battle.player(me.alliance)
                    if user and not user:status("dead") then
                        -- AE2E `0x080BCA56`: direct `AddActorHP`, NEVER triggers `AntiRecv`!
                        user:heal(s.heal_hp, false)
                        local cx, cy = field.center(user.panel_x, user.panel_y)
                        h.dim_effect(Vec3.new(cx, cy, 0), FX.heal, me.alliance)
                        battle.play_sound(SFX.recover)
                    end
                    s.phase = 6
                    me.timer = 60
                end
            else
                me.timer -= 1
                if me.timer <= 0 then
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

local function roll_hook(heal_hp: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = h.spawn_navi_ctrl(ROLL_CTRL, user, spec)
        if o then
            (o.state :: RollState).heal_hp = heal_hp
        end
        return o
    end
end

-- =============================================================================
-- 2. GutsMan / V2 / V3 (197..199):
--    AE2E `Dim 0x0D` (`0x080C4064`) + `Actor 0x1C` (`0x08093044`) + `Atk 0x39` (`0x080ACD40`):
--    - Aborts if user is on hole OR `(x + dir, y)` is hole / off-grid!
--    - Spawns 3 creeping `"10-00"` `anim 1` waves across `y = 1..3` from `x + dir` (`12`f/col, `0x7A`),
--      stopped per-row by holes, applying `Geddon1` crack/break (incl. own panels ahead!), non-Break!
-- =============================================================================
type GutsState = { col_x: number, alive_rows: number, started: boolean, waves_done: boolean, pose_tick: number }

local GUTSMAN_CTRL = new.kind {
    id = "navis/gutsman-controller",
    pool = "effect",
    state = { col_x = "i8", alive_rows = "u8", started = "bool", waves_done = "bool", pose_tick = "u8" },
    update = h.navi_phases {
        name = "GutsMan",
        appear = function(me: Object): boolean
            if me.phase_init == 0 then
                h.begin_navi(me, SPR.gutsman, false, "ground", SFX.navi_appear)
                -- AE2E `Act1C` (`0x080930EE`): warp-in `anim 4` (7f) -> `anim 0` (idle)
                me.anim, me.anim_loaded = 4, 0xFF
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 7 then
                me.anim, me.anim_loaded = 0, 0xFF
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            return me.timer >= 20
        end,
        leave = h.leave_anim(5),
        effect = function(me: Object)
            local s = me.state :: GutsState
            local side = me.alliance
            local dir = if side == 0 then 1 else -1
            if me.phase_init == 0 then
                if not field.solid(me.panel_x, me.panel_y) then
                    h.end_navi(me)
                    return
                end
                -- AE2E `Act1C` (`0x0809315E`): `anim 5` (49f punch), spawns waves at tick `25` (`0x19`)
                me.anim, me.anim_loaded = 5, 0xFF
                s.col_x = me.panel_x + dir
                s.alive_rows = 0x07
                s.started = false
                s.waves_done = false
                s.pose_tick = 0
                me.timer = 25
                me.phase_init = 4
                me:update_sprite_while_dimmed()
                return
            end

            s.pose_tick += 1
            -- AE2E `Act1C` (`0x080931AE..0x080931C8`): `anim 5` (49f) + `15`f hold -> `anim 6` flex
            if s.pose_tick == 64 then
                me.anim, me.anim_loaded = 6, 0xFF
            end

            if not s.waves_done then
                me.timer -= 1
                if me.timer <= 0 then
                    if not s.started then
                        local fx = me.panel_x + dir
                        if not field.valid(fx, me.panel_y) or not field.solid(fx, me.panel_y) then
                            s.waves_done = true
                        else
                            s.started = true
                            battle.shake_camera(1, 45)
                            battle.play_sound(SFX.prism_land)
                        end
                    end
                    if not s.waves_done then
                        local cx = s.col_x
                        if cx < 1 or cx > 6 or s.alive_rows == 0 then
                            s.waves_done = true
                        else
                            local stepped = false
                            for y = 1, 3 do
                                local bit = bit32.lshift(1, y - 1)
                                if bit32.btest(s.alive_rows, bit) then
                                    if field.valid(cx, y) and field.solid(cx, y) then
                                        stepped = true
                                        field.highlight(cx, y)
                                        local wx, wy = field.center(cx, y)
                                        -- AE2E `Atk39` (`0x080ACDA4..0x080ACDAA`): `10-00` faces left (`flip = alliance ^ 1`)
                                        h.dim_effect(Vec3.new(wx, wy, 0), FX.guts_wave, bit32.bxor(side, 1))
                                        h.dim_hitbox(me, {
                                            panel_x = cx,
                                            panel_y = y,
                                            element = 0,
                                            z = 0,
                                            region = regions.single,
                                            hit_effect = sparks.breaking,
                                            target = collision.hits_navis,
                                            self_type = collision.attack,
                                            damage = me.damage,
                                            stamina = me.stamina,
                                            hit_mod = 3,
                                        })
                                        h.geddon1_panel(cx, y)
                                    else
                                        s.alive_rows = bit32.band(s.alive_rows, bit32.bnot(bit))
                                    end
                                end
                            end
                            if stepped then
                                battle.play_sound(SFX.shockwave)
                                s.col_x = cx + dir
                                me.timer = 12
                            else
                                s.waves_done = true
                            end
                        end
                    end
                end
            end

            if s.waves_done and s.pose_tick >= 124 then
                h.end_navi(me)
                return
            end
            me:update_sprite_while_dimmed()
        end,
    },
}

-- =============================================================================
-- 3. ProtoMan / V2 / V3 (200..202):
--    AE2E `Dim 0x15` (`0x080C4B50`) + `Actor 0x23` (`0x08094108`):
--    - Appear: `SFX 0xDE` + `anim 4` (3f warp-in) -> `anim 0` (30f) = 33f total.
--    - Per valid target `(ex - dir, ey)` (solid, no obstacle/other-actor, ignores own MegaMan & `0x80` RESERVED):
--      `SFX 0xA8` + `anim 3` (3f) -> teleport + `anim 4` (3f) -> `anim 5` (24f, `SFX 0x75` @ tick 0;
--      WideSwrd `1x3` `collision.slash` `hit_mod=3` `z=32` + `0c-09 anim 0` at `pos.x + 44*dir` @ tick 12) -> 1f pause.
--    - Fizzles if `0` valid!
-- =============================================================================
type ProtoState = { count: number, idx: number, step: number, t1: number, t2: number, t3: number }

local PROTOMAN_CTRL = new.kind {
    id = "navis/protoman-controller",
    pool = "effect",
    state = { count = "u8", idx = "u8", step = "u8", t1 = "u8", t2 = "u8", t3 = "u8" },
    update = h.navi_phases {
        name = "ProtoMan",
        appear = function(me: Object): boolean
            if me.phase_init == 0 then
                h.begin_navi(me, SPR.protoman, false, "ground", SFX.navi_appear)
                me.anim, me.anim_loaded = 4, 0xFF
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
        leave = h.leave_anim(3),
        effect = function(me: Object)
            local s = me.state :: ProtoState
            local side = me.alliance
            local opp_side = bit32.bxor(side, 1)
            local dir = if side == 0 then 1 else -1

            if me.phase_init == 0 then
                local stands: { number } = {}
                local seen = 0
                for _, opp in battle.alive_actors(opp_side) do
                    local sx = opp.panel_x - dir
                    local sy = opp.panel_y
                    if h.panel_free_for_navi(me, sx, sy, true, true) then
                        local key = sx * 8 + sy
                        local bit = bit32.lshift(1, key)
                        if not bit32.btest(seen, bit) then
                            seen = bit32.bor(seen, bit)
                            table.insert(stands, sx * 16 + sy)
                        end
                    end
                end
                table.sort(stands, function(a: number, b: number): boolean
                    local ax, ay = math.floor(a / 16), a % 16
                    local bx, by = math.floor(b / 16), b % 16
                    if ax ~= bx then
                        return if side == 0 then ax < bx else ax > bx
                    end
                    return ay < by
                end)
                local n = math.min(#stands, 3)
                if n == 0 then
                    h.end_navi(me)
                    return
                end
                s.count = n
                s.idx = 1
                s.step = 0
                s.t1 = stands[1] or 0
                s.t2 = stands[2] or 0
                s.t3 = stands[3] or 0
                -- Step 0: `SFX 0xA8` + `anim 3` (3f warp-out)
                me.anim, me.anim_loaded = 3, 0xFF
                battle.play_sound(SFX.warp)
                me.timer = 3
                me.phase_init = 4
                me:update_sprite_while_dimmed()
                return
            end

            me.timer -= 1
            if me.timer > 0 then
                me:update_sprite_while_dimmed()
                return
            end

            if s.step == 0 then
                -- Step 1: teleport to `(sx, sy)` + `anim 4` (3f warp-in)
                local packed = if s.idx == 1 then s.t1 elseif s.idx == 2 then s.t2 else s.t3
                local sx = math.floor(packed / 16)
                local sy = packed % 16
                h.move_navi(me, sx, sy)
                me.anim, me.anim_loaded = 4, 0xFF
                s.step = 1
                me.timer = 3
            elseif s.step == 1 then
                -- Step 2: start `anim 5` (24f swing) + `SFX 0x75` on tick 0; hit spawns at tick 12
                me.anim, me.anim_loaded = 5, 0xFF
                battle.play_sound(SFX.sword)
                s.step = 2
                me.timer = 12
            elseif s.step == 2 then
                -- Step 3 (tick 12 of `anim 5`): WideSwrd `1x3` hitbox + `0c-09 anim 0` slash VFX; finish remaining 12f
                local hx = me.panel_x + dir
                local hy = me.panel_y
                if field.valid(hx, hy) then
                    h.dim_hitbox(me, {
                        panel_x = hx,
                        panel_y = hy,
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
                    local px = int.i32(me.pos.x + dir * 0x2C_0000)
                    h.dim_effect(Vec3.new(px, me.pos.y, 0), FX.slash, side)
                end
                s.step = 3
                me.timer = 12
            elseif s.step == 3 then
                -- Step 4: 1f pause after `anim 5` finishes before next target / leave
                s.step = 4
                me.timer = 1
            else
                s.idx += 1
                if s.idx > s.count then
                    h.end_navi(me)
                    return
                end
                me.anim, me.anim_loaded = 3, 0xFF
                battle.play_sound(SFX.warp)
                s.step = 0
                me.timer = 3
            end
            me:update_sprite_while_dimmed()
        end,
    },
}

-- =============================================================================
-- 4. AirMan / V2 / V3 (203..205):
--    AE2E `Dim 0x10` (`0x080C4424`) + `Actor 0x1F` (`0x08093714`) + `Atk 0x3C` (`0x080AD288`):
--    - Aborts if user is on hole.
--    - Spawns 3 `"10-0f"` tornadoes (`0xEE`) at `(x + dir, 1..3)` (solid & unblocked):
--      spins `34`f (`1x`), re-arms at frame `35` (`2x` point-blank hit!), then sweeps forward at
--      `4.0 / 3.3 / 2.9` px/f (`1x` per further col, stopping on holes).
-- =============================================================================
type AirTornadoState = { phase: number, speed: number, last_px: number }

local function dec_pack1_count(me: Object)
    local owner = me.related1
    if owner and owner.active then
        local s = owner.state :: { count: number }
        if s.count > 0 then
            s.count -= 1
        end
    end
end

local AIR_ROW_SPEEDS = { 0x04_0000, 0x03_4CCC, 0x02_E666 }

local AIRMAN_TORNADO_KIND = new.kind {
    id = "navis/airman-tornado",
    pool = "attack",
    state = { phase = "u8", speed = "i32", last_px = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if
                not field.valid(me.panel_x, me.panel_y)
                or not field.solid(me.panel_x, me.panel_y)
                or bit32.btest(field.flags(me.panel_x, me.panel_y), 0x08000000)
            then
                dec_pack1_count(me)
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.airman_tornado)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.run_while_dimmed = true
            local s = me.state :: AirTornadoState
            s.phase = 0
            s.last_px = me.panel_x
            s.speed = AIR_ROW_SPEEDS[me.panel_y] or 0x03_4CCC
            me.timer = 34
            if not me:create_collision() then
                dec_pack1_count(me)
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
            end
            local s = me.state :: AirTornadoState
            if s.phase == 0 then
                me.timer -= 1
                if me.timer <= 0 then
                    -- AE2E `0x080AD3CA`: re-arms collision on `(x + dir, y)` at sweep start (`2x` point-blank hit)!
                    s.phase = 1
                    s.last_px = me.panel_x
                    c:set_region(regions.single)
                end
            else
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + me.facing * s.speed), p.y, p.z)
                me:set_panel_from_coordinates()
                if not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                if me.panel_x ~= s.last_px then
                    s.last_px = me.panel_x
                    c.panel_x, c.panel_y = me.panel_x, me.panel_y
                    c:set_region(regions.single)
                end
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite_while_dimmed()
        else
            dec_pack1_count(me)
            me:destroy()
        end
    end,
}

-- =============================================================================
-- 5. QuickMan / V2 / V3 (206..208):
--    AE2E `Dim 0x0F` (`0x080C42E4`) + `Actor 0x1E` (`0x080934D8`) + `Atk 0x3B` (`0x080AD0CC`):
--    - Aborts if user is on hole OR `x + dir` off-grid.
--    - Non-Sword `collision.attack`, `8` px/f (`5`f/panel) over holes; re-arms ONLY on panel change
--      so intermediate columns take `2x` hits while turnaround column (`6` or `1`) takes `1x`!
-- =============================================================================
type QuickBoomerangState = { returning: boolean, home_x: number, last_px: number }

local QUICK_BOOMERANG_KIND = new.kind {
    id = "navis/quick-boomerang",
    pool = "attack",
    state = { returning = "bool", home_x = "u8", last_px = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if not field.valid(me.panel_x, me.panel_y) then
                dec_pack1_count(me)
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.quick_boomerang)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x28_0000)
            me.run_while_dimmed = true
            local s = me.state :: QuickBoomerangState
            s.returning = false
            s.last_px = me.panel_x
            if not me:create_collision() then
                dec_pack1_count(me)
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(SFX.zapring)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: QuickBoomerangState
            local dir = if s.returning then -me.facing else me.facing
            local p = me.pos
            local nx = int.i32(p.x + dir * 0x08_0000)
            if not s.returning then
                local turn_col = if me.alliance == 0 then 6 else 1
                local turn_cx, _ = field.center(turn_col, me.panel_y)
                if (me.facing > 0 and nx >= turn_cx) or (me.facing < 0 and nx <= turn_cx) then
                    nx = turn_cx
                    s.returning = true
                end
            end
            me.pos = Vec3.new(nx, p.y, p.z)
            me:set_panel_from_coordinates()
            if s.returning and me.panel_x == s.home_x then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            -- AE2E `0x080AD22C`: re-arms ONLY when `panel_x` changes!
            if me.panel_x ~= s.last_px then
                s.last_px = me.panel_x
                c.panel_x, c.panel_y = me.panel_x, me.panel_y
                c:set_region(regions.single)
            end
            c:present()
            me:update_sprite_while_dimmed()
        else
            dec_pack1_count(me)
            me:destroy()
        end
    end,
}

-- =============================================================================
-- 7. ShadoMan / V2 / V3 (212..214):
--    AE2E `Dim 0x13` (`0x080C47D4`) + `Actor 0x20` (`0x08093964`) + `Atk 0x3D` (`0x080AD494`):
--    - Hides MegaMan (`user_stays = false`, `pre_wait = 30`, `DimCanSpawnAtUserPanel` check),
--      spawns 3 airborne `"08-03"` clones (`z = 48`) on back col `(1, 1..3)`/`(6, 1..3)`.
--    - Clones play `SFX 0xDE` + `anim 4` (6f) -> `anim 0` (`40/30/20`f) -> `anim 5` (5f) ->
--      `SFX 0xB7` + `Atk3D` -> hold 60f -> `FX.puff` at `(x, y, z + 32 = 80)` + move to `z = 160` -> 30f -> free.
--    - Shurikens drop 10f (visible last 7f) -> `SFX 0x7B` + 1f `1x1` `collision.slash` (even over holes!) ->
--      30f hold (staying in `anim 0`) -> 60f blink (`bit32.btest(timer, 2)`) -> free.
-- =============================================================================
type ShadowCtrlState = { active_clones: number }
type ShadowCloneState = { stage: number, delay: number, tx: number, ty: number, has_target: boolean }
type ShadowShurikenState = { stage: number }

local function dec_shadow_clones(me: Object)
    local owner = me.related1
    if owner and owner.active then
        local os = owner.state :: ShadowCtrlState
        if os.active_clones > 0 then
            os.active_clones -= 1
        end
    end
end

local SHADOW_SHURIKEN_KIND = new.kind {
    id = "navis/shadow-shuriken",
    pool = "attack",
    state = { stage = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            -- AE2E `Atk3D_ShadowShuriken` (`0x080AD494`, spawner `0x080AD5CE`):
            -- Anchored directly at target `(tx, ty, z = 0)` so `10-1c` `anim 0` plays its built-in
            -- 7f diagonal drop with Part 0 ground shadow on the target panel (hidden for first 3f).
            if not field.valid(me.panel_x, me.panel_y) then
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
            ;(me.state :: ShadowShurikenState).stage = 0
            me.timer = 10
            me.run_while_dimmed = true
            me:set_lifecycle("update")
        elseif l == "update" then
            local s = me.state :: ShadowShurikenState
            if s.stage == 0 then
                if me.timer == 7 then
                    me.visible = true
                    me.anim, me.anim_loaded = 0, 0xFF
                end
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 1
                    battle.play_sound(SFX.crack)
                    h.dim_hitbox(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0,
                        region = regions.single,
                        hit_effect = nil,
                        target = collision.hits_navis,
                        self_type = collision.slash,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    -- Let `anim 0` finish its settle frames (do NOT cut to `anim 1` and do NOT check `field.solid`).
                    me.timer = 30
                end
            elseif s.stage == 1 then
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 2
                    me.timer = 60
                    me.visible = bit32.btest(me.timer, 2)
                end
            else
                me.timer -= 1
                if me.timer <= 0 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.visible = bit32.btest(me.timer, 2)
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
        else
            me:destroy()
        end
    end,
}

local SHADOW_CLONE_KIND = new.kind {
    id = "navis/shadowman-clone",
    pool = "effect",
    state = { stage = "u8", delay = "u8", tx = "u8", ty = "u8", has_target = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.shadoman)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            -- AE2E `Act20` (`0x08093A12`): `SFX 0xDE` + appear `anim 4` (6f) -> `anim 0` (`delay`f)
            me.anim, me.anim_loaded = 4, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x30_0000)
            battle.play_sound(SFX.navi_appear)
            ;(me.state :: ShadowCloneState).stage = 0
            me.timer = 6
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local s = me.state :: ShadowCloneState
            me.timer -= 1
            if me.timer <= 0 then
                if s.stage == 0 then
                    -- Finish `anim 4` (6f) -> idle `anim 0` for `delay` (`40/30/20`f)
                    me.anim, me.anim_loaded = 0, 0xFF
                    s.stage = 1
                    me.timer = s.delay
                elseif s.stage == 1 then
                    if s.has_target then
                        -- AE2E `Act20` (`0x08093A76`): throw `anim 5` (5f windup), spawns `Atk3D` 5f later
                        me.anim, me.anim_loaded = 5, 0xFF
                        s.stage = 2
                        me.timer = 5
                    else
                        h.dim_effect(Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + 0x20_0000)), FX.puff, me.alliance)
                        me.pos = Vec3.new(me.pos.x, me.pos.y, 0xA0_0000)
                        s.stage = 4
                        me.timer = 30
                    end
                elseif s.stage == 2 then
                    battle.play_sound(SFX.shuriken_throw)
                    local sh = battle.spawn(SHADOW_SHURIKEN_KIND)
                    if sh then
                        sh.panel_x, sh.panel_y = s.tx, s.ty
                        sh.alliance, sh.flip = me.alliance, me.flip
                        sh.element = 0
                        sh.run_while_dimmed = true
                        sh:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                    end
                    s.stage = 3
                    me.timer = 60
                elseif s.stage == 3 then
                    h.dim_effect(Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + 0x20_0000)), FX.puff, me.alliance)
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0xA0_0000)
                    s.stage = 4
                    me.timer = 30
                else
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            me:update_sprite_while_dimmed()
        else
            dec_shadow_clones(me)
            me:destroy()
        end
    end,
}

local SHADOMAN_CTRL = new.kind {
    id = "navis/shadoman-controller",
    pool = "effect",
    state = { active_clones = "u8" },
    update = h.navi_phases {
        name = "ShadoMan",
        user_stays = false,
        pre_wait = 30,
        post_wait = 15,
        effect = function(me: Object)
            local st = me.state :: ShadowCtrlState
            if me.phase_init == 0 then
                local side = me.alliance
                local opp_side = bit32.bxor(side, 1)
                local back_x = if side == 0 then 1 else 6
                local enemies = battle.alive_actors(opp_side)
                local targets: { Object } = {}
                if #enemies == 1 then
                    targets = { enemies[1], enemies[1], enemies[1] }
                elseif #enemies == 2 then
                    local hi, lo = enemies[1], enemies[2]
                    if enemies[2].hp > enemies[1].hp then
                        hi, lo = enemies[2], enemies[1]
                    end
                    targets = { hi, lo, hi }
                elseif #enemies >= 3 then
                    targets = { enemies[1], enemies[2], enemies[3] }
                end
                st.active_clones = 0
                local delays = { 40, 30, 20 }
                for y = 1, 3 do
                    local cl = battle.spawn(SHADOW_CLONE_KIND)
                    if cl then
                        cl.related1 = me
                        cl.panel_x, cl.panel_y = back_x, y
                        cl.alliance, cl.flip = side, me.flip
                        cl.run_while_dimmed = true
                        cl:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                        local cs = cl.state :: ShadowCloneState
                        cs.delay = delays[y]
                        local tgt = targets[y]
                        if tgt then
                            cs.has_target = true
                            cs.tx, cs.ty = tgt.panel_x, tgt.panel_y
                        else
                            cs.has_target = false
                        end
                        st.active_clones += 1
                    end
                end
                me.phase_init = 4
                return
            end
            if st.active_clones <= 0 then
                h.end_navi(me)
            end
        end,
    },
}

-- =============================================================================
-- 8. KnightMn / V2 / V3 (215..217):
--    AE2E `Dim 0x19` (`0x080C4F9C`) + `Actor 0x2D` (`0x08097B38`) + `Atk 0x4D` (`0x080AEEAC`):
--    - Drops from `z = 100` onto user's panel (`0x7E`, no hole abort, no panel crack/break).
--    - Orbits `"10-38"` `anim 13` (`0x7F`, `26`f, `rx = 40, ry = 30`) around `3x3` ring starting &
--      ending at `(kx - dir, ky)` (`2x` hit behind user, `1x` on other 7 panels; `Break + Confuse 180f`).
-- =============================================================================
-- Exact 26-frame GBA `sin`/`cos` ellipse (`angle = 0, 10, ..., 250` / `256`, `rx = 40`, `ry = 30`):
local KNIGHT_ORBIT_XY: { { number } } = {
    { 40, 0 }, { 38, 7 }, { 35, 14 }, { 29, 20 }, { 22, 24 }, { 13, 28 }, { 3, 29 },
    { -6, 29 }, { -15, 27 }, { -23, 24 }, { -30, 19 }, { -36, 12 }, { -39, 5 }, { -39, -2 },
    { -38, -9 }, { -34, -15 }, { -28, -21 }, { -20, -25 }, { -11, -28 }, { -2, -29 },
    { 7, -29 }, { 16, -27 }, { 25, -23 }, { 31, -17 }, { 36, -11 }, { 39, -4 },
}

type KnightBallState = { kx: number, ky: number, tick: number, last_px: number, last_py: number }
type KnightManState = { stage: number, vz: number, behind_body: boolean, ball_active: boolean }

local function position_knight_ball(me: Object, s: KnightBallState, c: Collision, tick: number)
    local dir = if me.alliance == 0 then 1 else -1
    local cx, cy = field.center(s.kx, s.ky)
    local orb = KNIGHT_ORBIT_XY[tick]
    local ox = -dir * orb[1] * 0x10000
    local oy = orb[2] * 0x10000
    me.pos = Vec3.new(int.i32(cx + ox), int.i32(cy + oy), 0x1C_0000)
    me:set_panel_from_coordinates()
    if me.panel_x ~= s.last_px or me.panel_y ~= s.last_py then
        s.last_px, s.last_py = me.panel_x, me.panel_y
        if field.valid(me.panel_x, me.panel_y) then
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:set_region(regions.single)
        else
            c:set_region(nil)
        end
    end
end

local KNIGHT_BALL_KIND = new.kind {
    id = "navis/knight-ball",
    pool = "attack",
    state = { kx = "u8", ky = "u8", tick = "u8", last_px = "u8", last_py = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local s = me.state :: KnightBallState
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.knight_ball)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 13, 0xFF
            me.run_while_dimmed = true
            s.tick = 1
            s.last_px = 0xFF
            s.last_py = 0xFF
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.breaking, collision.hits_navis, 3)
            me.collision.status_base = statuses.confuse
            me.collision:set_hit_effect(sparks.breaking)
            position_knight_ball(me, s, me.collision, 1)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: KnightBallState
            s.tick += 1
            if s.tick > 26 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            position_knight_ball(me, s, c, s.tick)
            c:present()
            me:update_sprite_while_dimmed()
        else
            local owner = me.related1
            if owner and owner.lifecycle ~= "destroy" then
                (owner.state :: KnightManState).ball_active = false
            end
            me:destroy()
        end
    end,
}

-- AE2E `Atk4A_KnightBallIdle` (`0x080AEA24`, spawner `0x080AEB3C`):
-- KnightMan's held mace overlay (`10-38`, `SpriteNoShadow`, `flip = alliance ^ 1`),
-- mirroring KnightMan's `anim` (`0..12`) and applying `dy = -1, dz = -1` while `behind_body` (`obj[+0xC] != 0`).
local KNIGHT_IDLE_BALL_KIND = new.kind {
    id = "navis/knight-idle-ball",
    pool = "attack",
    update = function(me: Object)
        local l = me.lifecycle
        local owner = me.related1
        if l == "init" then
            if not owner then
                me:free()
                return
            end
            me.visible = owner.visible
            local sp = me.sprite
            sp:load(SPR.knight_ball)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(owner.alliance, 1))
            me.anim, me.anim_loaded = owner.anim, 0xFF
            me.pos = if (owner.state :: KnightManState).behind_body then Vec3.new(owner.pos.x, int.i32(owner.pos.y - 0x10000), int.i32(owner.pos.z - 0x10000)) else owner.pos
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            if me.visible then
                me:update_sprite_while_dimmed()
            end
        elseif l == "update" then
            if not owner or owner.lifecycle == "destroy" or not owner.visible then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local os = owner.state :: KnightManState
            local p = owner.pos
            if os.behind_body then
                me.pos = Vec3.new(p.x, int.i32(p.y - 0x10000), int.i32(p.z - 0x10000))
            else
                me.pos = p
            end
            me.visible = owner.visible
            if me.anim ~= owner.anim then
                me.anim, me.anim_loaded = owner.anim, 0xFF
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
        else
            me:destroy()
        end
    end,
}

local KNIGHTMAN_CTRL = new.kind {
    id = "navis/knightman-controller",
    pool = "actor", -- AE2E `Act2D` (Pool 1): draws before Pool 3 `Atk4A`/`Atk4D` mace when `behind_body` is false.
    state = { stage = "u8", vz = "i32", behind_body = "bool", ball_active = "bool" },
    update = h.navi_phases {
        name = "KnightMn",
        appear = function(me: Object): boolean
            local s = me.state :: KnightManState
            if me.phase_init == 0 then
                -- AE2E `Act2D_KnightMan` (`0x08097B5C` + `0x08097BE4`):
                -- Spawn `Atk4A` idle mace (NO appear SFX `0xDE`), drop from `z = 100` with `vz = 0, g = 0.25 px/f^2`
                -- (`0x4000`, 28f), then `SFX 0x7E` + `shake_camera(1, 15)` + `anim 12` + `30`f landing pause!
                h.begin_navi(me, SPR.knightman, false, "ground", nil, true)
                me.anim, me.anim_loaded = 11, 0xFF
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0x64_0000)
                s.stage = 0
                s.vz = 0
                s.behind_body = true
                s.ball_active = false
                local idle_ball = battle.spawn(KNIGHT_IDLE_BALL_KIND)
                if idle_ball then
                    idle_ball.related1 = me
                    idle_ball.panel_x, idle_ball.panel_y = me.panel_x, me.panel_y
                    idle_ball.alliance, idle_ball.flip = me.alliance, me.flip
                    idle_ball.run_while_dimmed = true
                end
                me.phase_init = 4
                me:update_sprite_while_dimmed()
                return false
            end
            if s.stage == 0 then
                s.vz = int.i32(s.vz + 0x4000)
                local p = me.pos
                local nz = int.i32(p.z - s.vz)
                if nz <= 0 then
                    me.pos = Vec3.new(p.x, p.y, 0)
                    battle.shake_camera(1, 15)
                    battle.play_sound(SFX.prism_land)
                    me.anim, me.anim_loaded = 12, 0xFF
                    me.timer = 30 -- AE2E `0x08097C26`: 30f landing pause
                    s.stage = 1
                else
                    me.pos = Vec3.new(p.x, p.y, nz)
                end
            else
                me.timer -= 1
                if me.timer <= 0 then
                    me:update_sprite_while_dimmed()
                    return true
                end
            end
            me:update_sprite_while_dimmed()
            return false
        end,
        leave = function(me: Object): boolean
            local s = me.state :: KnightManState
            if me.phase_init == 0 then
                -- AE2E `0x08097D30`: `anim 10` (`6E` crouch) -> `anim 11` jump upward (`z += 8 px/f` to `z > 140`) -> `30`f wait.
                me.anim, me.anim_loaded = 10, 0xFF
                s.stage = 0
                me.timer = 6
                me.phase_init = 4
            end
            if s.stage == 0 then
                me.timer -= 1
                if me.timer <= 0 then
                    me.anim, me.anim_loaded = 11, 0xFF
                    s.stage = 1
                end
            elseif s.stage == 1 then
                local p = me.pos
                local nz = int.i32(p.z + 0x08_0000)
                me.pos = Vec3.new(p.x, p.y, nz)
                if nz > 140 * 0x10000 then
                    me.timer = 30 -- AE2E `0x08097D66`: 30f wait offscreen (keep visible so `Atk4A` stays alive at `z > 140`)
                    s.stage = 2
                end
            else
                me.timer -= 1
                if me.timer <= 0 then
                    return true
                end
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
            return false
        end,
        effect = function(me: Object)
            local s = me.state :: KnightManState
            if me.phase_init == 0 then
                -- AE2E `0x08097C6C`: clear `behind_body` (`obj[+0xC] = 0`), play `anim 7` (`10E`) -> hold `30`f (`0x08097C9A`).
                s.behind_body = false
                me.anim, me.anim_loaded = 7, 0xFF
                s.stage = 0
                me.timer = 10
                me.phase_init = 4
            elseif s.stage == 0 then
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 1
                    me.timer = 30
                end
            elseif s.stage == 1 then
                me.timer -= 1
                if me.timer <= 0 then
                    -- AE2E `0x08097CAC`: `anim 8` + `SFX 0x7F` + spawn `Atk 0x4D` (26f orbit), wait until ball ends.
                    me.anim, me.anim_loaded = 8, 0xFF
                    battle.play_sound(SFX.charge_shot)
                    s.ball_active = true
                    local ball = battle.spawn(KNIGHT_BALL_KIND)
                    if ball then
                        ball.related1 = me
                        ball.panel_x, ball.panel_y = me.panel_x, me.panel_y
                        ball.alliance, ball.flip = me.alliance, me.flip
                        ball.element = 0
                        ball.run_while_dimmed = true
                        ball:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                        local bs = ball.state :: KnightBallState
                        bs.kx, bs.ky = me.panel_x, me.panel_y
                    else
                        s.ball_active = false
                    end
                    s.stage = 2
                end
            elseif s.stage == 2 then
                if not s.ball_active then
                    -- AE2E `0x08097CE6`: `anim 9` (`9E` recovery) held for `60`f (`0x3C`)!
                    me.anim, me.anim_loaded = 9, 0xFF
                    me.timer = 60
                    s.stage = 3
                end
            else
                me.timer -= 1
                if me.timer <= 0 then
                    me.anim, me.anim_loaded = 0, 0xFF
                    h.end_navi(me)
                    return
                end
            end
            me:update_sprite_while_dimmed()
        end,
    },
}

-- =============================================================================
-- 9. MagnetMn / V2 / V3 (218..220):
--    AE2E `Dim 0x1E` (`0x080C5594`) + `Actor 0x33` (`0x08099BC0`) + `Atk 0x57` (`0x080B02C4`):
--    - STRICT SAME-ROW TARGETING: fizzles unless an enemy is on `me.panel_y`!
--    - If `mirror_x = 2 * tx - me.panel_x` is in-bounds `1..6` & unoccupied (holes OK), spawns
--      `"08-05"` `pal = 1` clone (`0x92`) and clashes (`0xDD`) for `2x` (`260/280/300` Elec + Break + Blind 300f)!
-- =============================================================================
type MagnetCloneState = { base_x: number, dest_x: number, ticks: number }

local MAGNET_CLONE_KIND = new.kind {
    id = "navis/magnet-clone",
    pool = "effect",
    state = { base_x = "i32", dest_x = "i32", ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.magnetman)
            sp.palette = 1
            sp.shadow = "ground"
            sp:set_flip(me.alliance) -- faces inward toward target (`-dir`)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            ;(me.state :: MagnetCloneState).base_x = me.pos.x
            me.timer = 0
            me.run_while_dimmed = true
            battle.play_sound(SFX.style_transform)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local s = me.state :: MagnetCloneState
            me.timer += 1
            if me.timer == 15 then
                me.anim, me.anim_loaded = 4, 0xFF
            elseif me.timer > 15 and me.timer <= 25 then
                local vib = if ((me.timer - 16) % 4) < 2 then 0x02_0000 else -0x02_0000
                me.pos = Vec3.new(int.i32(s.base_x + vib), me.pos.y, 0)
            elseif me.timer > 25 and me.timer <= 35 then
                local k = me.timer - 25
                local nx = int.i32(s.base_x + math.floor((s.dest_x - s.base_x) * k * k / 100))
                me.pos = Vec3.new(nx, me.pos.y, 0)
            elseif me.timer > 35 and me.timer <= 45 then
                local vib = if ((me.timer - 36) % 4) < 2 then 0x02_0000 else -0x02_0000
                me.pos = Vec3.new(int.i32(s.dest_x + vib), me.pos.y, 0)
            elseif me.timer >= 46 then
                me.pos = Vec3.new(s.dest_x, me.pos.y, 0)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type MagnetState = { tx: number, mirror_x: number, bipolar: boolean, start_x: number, dest_x: number }

-- AE2E `0x08099F9E`: checks in-bounds + `PanelFlagCheck(mx, y, req=0, forbid=0x3E100000)`.
-- Allows holes (`req=0`) and `RESERVED` panels (`0x80` is excluded from `forbid`), while
-- rejecting missing panels, obstacles/floating flags (`0x30900000`), and other living actors.
local function magnet_clone_panel_free(me: Object, x: number, y: number): boolean
    if not field.valid(x, y) then
        return false
    end
    local p = field.panel(x, y)
    if not p or p.kind == "missing" then
        return false
    end
    if bit32.btest(field.flags(x, y), 0x30900000) then
        return false
    end
    local user = me.related1 or battle.player(me.alliance)
    for s = 0, 1 do
        for _, act in battle.alive_actors(s) do
            if act ~= user and act.panel_x == x and act.panel_y == y then
                return false
            end
        end
    end
    return true
end

local MAGNETMAN_CTRL = new.kind {
    id = "navis/magnetman-controller",
    pool = "effect",
    state = { tx = "u8", mirror_x = "i8", bipolar = "bool", start_x = "i32", dest_x = "i32" },
    update = h.navi_phases {
        name = "MagnetMn",
        appear = h.appear_warp(SPR.magnetman, false, "ground"),
        leave = h.leave_warp(),
        effect = function(me: Object)
            local s = me.state :: MagnetState
            local side = me.alliance
            local opp_side = bit32.bxor(side, 1)
            local dir = if side == 0 then 1 else -1

            if me.phase_init == 0 then
                local best_x = 0
                for _, opp in battle.alive_actors(opp_side) do
                    local ahead = if side == 0 then opp.panel_x >= me.panel_x else opp.panel_x <= me.panel_x
                    if opp.panel_y == me.panel_y and ahead then
                        if best_x == 0 or (if side == 0 then opp.panel_x < best_x else opp.panel_x > best_x) then
                            best_x = opp.panel_x
                        end
                    end
                end
                if best_x == 0 then
                    h.end_navi(me)
                    return
                end
                s.tx = best_x
                local mx = 2 * best_x - me.panel_x
                s.mirror_x = mx
                s.bipolar = magnet_clone_panel_free(me, mx, me.panel_y)
                local tcx, _ = field.center(best_x, me.panel_y)
                s.start_x = me.pos.x
                s.dest_x = int.i32(tcx - dir * 0x1E_0000)
                if s.bipolar then
                    local cl = battle.spawn(MAGNET_CLONE_KIND)
                    if cl then
                        cl.panel_x, cl.panel_y = mx, me.panel_y
                        cl.alliance = side
                        cl.run_while_dimmed = true
                        ;(cl.state :: MagnetCloneState).dest_x = int.i32(tcx + dir * 0x1E_0000)
                    end
                end
                me.timer = 0
                me.phase_init = 4
                me:update_sprite_while_dimmed()
                return
            end

            me.timer += 1
            if me.timer == 15 then
                me.anim, me.anim_loaded = 4, 0xFF
                -- Sweep intermediate panels between poles and `s.tx` (`1x` Elec + Break + Blind)
                local x = me.panel_x + dir
                while (dir > 0 and x < s.tx) or (dir < 0 and x > s.tx) do
                    h.dim_hitbox(me, {
                        panel_x = x,
                        panel_y = me.panel_y,
                        element = 3,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.elec,
                        target = collision.hits_navis,
                        self_type = collision.breaking,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                        status = statuses.blind,
                    })
                    x += dir
                end
                if s.bipolar then
                    local cx = s.mirror_x - dir
                    while (dir > 0 and cx > s.tx) or (dir < 0 and cx < s.tx) do
                        h.dim_hitbox(me, {
                            panel_x = cx,
                            panel_y = me.panel_y,
                            element = 3,
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.elec,
                            target = collision.hits_navis,
                            self_type = collision.breaking,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                            status = statuses.blind,
                        })
                        cx -= dir
                    end
                end
            elseif me.timer > 15 and me.timer <= 25 then
                local vib = if ((me.timer - 16) % 4) < 2 then 0x02_0000 else -0x02_0000
                me.pos = Vec3.new(int.i32(s.start_x + vib), me.pos.y, 0)
            elseif me.timer > 25 and me.timer <= 35 then
                local k = me.timer - 25
                local nx = int.i32(s.start_x + math.floor((s.dest_x - s.start_x) * k * k / 100))
                me.pos = Vec3.new(nx, me.pos.y, 0)
                if me.timer == 35 then
                    -- AE2E `0x08099DF0`: `damage << bipolar` (`260/280/300` Elec + Break + Blind 300f)!
                    local clash_dmg = if s.bipolar then me.damage * 2 else me.damage
                    h.dim_hitbox(me, {
                        panel_x = s.tx,
                        panel_y = me.panel_y,
                        element = 3,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.elec,
                        target = collision.hits_navis,
                        self_type = collision.breaking,
                        damage = clash_dmg,
                        stamina = me.stamina,
                        hit_mod = 3,
                        status = statuses.blind,
                    })
                    battle.play_sound(SFX.magnet_clash)
                end
            elseif me.timer > 35 and me.timer <= 45 then
                local vib = if ((me.timer - 36) % 4) < 2 then 0x02_0000 else -0x02_0000
                me.pos = Vec3.new(int.i32(s.dest_x + vib), me.pos.y, 0)
            elseif me.timer >= 46 then
                me.pos = Vec3.new(s.dest_x, me.pos.y, 0)
                me.anim, me.anim_loaded = 0, 0xFF
                h.end_navi(me)
                return
            end
            me:update_sprite_while_dimmed()
        end,
    },
}

-- =============================================================================
-- 10. FreezeMn / V2 / V3 (221..223):
--     AE2E `Dim 0x24` (`0x080C5D98`) + `Actor 0x43` (`0x0809EBF8`) + `Atk 0x6E` (`0x080B4444`):
--     - Aborts if user is on hole.
--     - Windup: `18`f `anim 3` -> `SFX 0x124` -> `30`f -> `10-4b` aura -> `60`f (`108`f total windup).
--     - Drops `8` `"10-49"` Aqua icicles (`20`f apart, `z = 80 -> 0` under gravity `0.25 px/f²`),
--       on solid landing `SFX 0xF4` + `10`f ±1px shake + `10`f embedded + `30`f blink;
--       post-8th hold `120`f -> `7`f `anim 5` -> `30`f wait -> warp-out!
-- =============================================================================
type FreezeIcicleState = { stage: number, vz: number, base_x: number }

local FREEZE_ICICLE_KIND = new.kind {
    id = "navis/freeze-icicle",
    pool = "attack",
    state = { stage = "u8", vz = "i32", base_x = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: FreezeIcicleState
        if l == "init" then
            if not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.freeze_icicle)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x50_0000)
            s.stage = 0
            s.vz = 0
            s.base_x = me.pos.x
            me.timer = 0
            me.run_while_dimmed = true
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.aqua)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if s.stage < 3 then
                me:hit_spark()
                if c.hit_flags ~= 0 then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            if s.stage == 0 then
                field.highlight(me.panel_x, me.panel_y)
                s.vz = int.i32(s.vz + 0x4000)
                local p = me.pos
                local nz = math.max(0, int.i32(p.z - s.vz))
                me.pos = Vec3.new(p.x, p.y, nz)
                if nz < 0x1E_0000 then
                    c.panel_x, c.panel_y = me.panel_x, me.panel_y
                    c:set_region(regions.single)
                end
                if nz == 0 then
                    if field.solid(me.panel_x, me.panel_y) then
                        battle.play_sound(SFX.icicle_shatter)
                        s.base_x = me.pos.x
                        s.stage = 1
                        me.timer = 10
                    else
                        c:set_region(nil)
                        h.dim_effect(Vec3.new(p.x, p.y, 0), FX.splash, me.alliance)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                end
            elseif s.stage == 1 then
                me.timer -= 1
                local dx = if me.timer % 2 == 0 then 0x01_0000 else -0x01_0000
                me.pos = Vec3.new(int.i32(s.base_x + dx), me.pos.y, 0)
                if me.timer <= 0 then
                    me.pos = Vec3.new(s.base_x, me.pos.y, 0)
                    s.stage = 2
                    me.timer = 10
                end
            elseif s.stage == 2 then
                me.timer -= 1
                if me.timer <= 0 then
                    c:set_region(nil)
                    s.stage = 3
                    me.timer = 30
                end
            else
                me.timer -= 1
                me.visible = (me.timer % 2 == 0)
                if me.timer <= 0 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            if s.stage < 3 then
                c:present()
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

-- =============================================================================
-- Shared Pack1 Controller for AirMan (1), QuickMan (2), CutMan (3), FreezeMn (4)!
-- =============================================================================
type Pack1State = { mode: number, count: number, sub_phase: number, wait_t: number }

local PACK1_SPRITES: { [number]: SpriteAsset } = {
    [1] = SPR.airman,
    [2] = SPR.quickman,
    [3] = SPR.cutman,
    [4] = SPR.freezeman,
}

local freezeman_warp_in = h.appear_warp(SPR.freezeman, false, "ground")
local freezeman_warp_out = h.leave_warp()
local pack1_leave_2 = h.leave_anim(2)
local pack1_leave_3 = h.leave_anim(3)

local PACK1_CTRL = new.kind {
    id = "navis/pack1-controller",
    pool = "effect",
    state = { mode = "u8", count = "u8", sub_phase = "u8", wait_t = "u8" },
    update = h.navi_phases {
        name = "NaviPack1",
        appear = function(me: Object): boolean
            local s = me.state :: Pack1State
            if s.mode == 4 then
                return freezeman_warp_in(me)
            end
            local sp = PACK1_SPRITES[s.mode] or SPR.airman
            if me.phase_init == 0 then
                h.begin_navi(me, sp, false, "ground", SFX.navi_appear)
                h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), FX.warp, me.alliance)
                me.timer = 0
                me.phase_init = 4
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            return me.timer >= 20
        end,
        leave = function(me: Object): boolean
            local s = me.state :: Pack1State
            if s.mode == 4 then
                return freezeman_warp_out(me)
            elseif s.mode == 2 then
                return pack1_leave_2(me)
            end
            return pack1_leave_3(me)
        end,
        effect = function(me: Object)
            local s = me.state :: Pack1State
            local side = me.alliance
            local opp_side = bit32.bxor(side, 1)
            local dir = if side == 0 then 1 else -1

            if me.phase_init == 0 then
                if not field.solid(me.panel_x, me.panel_y) then
                    h.end_navi(me)
                    return
                end
                if (s.mode == 2 or s.mode == 3) and not field.valid(me.panel_x + dir, me.panel_y) then
                    h.end_navi(me)
                    return
                end
                s.count = 0
                s.sub_phase = 0
                s.wait_t = 0
                if s.mode == 1 then
                    me.anim, me.anim_loaded = 5, 0xFF
                    battle.play_sound(SFX.air_tornado)
                    local sx = me.panel_x + dir
                    for y = 1, 3 do
                        if field.valid(sx, y) and field.solid(sx, y) then
                            local tor = battle.spawn(AIRMAN_TORNADO_KIND)
                            if tor then
                                tor.panel_x, tor.panel_y = sx, y
                                tor.alliance, tor.flip = side, me.flip
                                tor.element = 0
                                tor.run_while_dimmed = true
                                tor.related1 = me
                                tor:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                                s.count += 1
                            end
                        end
                    end
                elseif s.mode == 2 then
                    me.anim, me.anim_loaded = 5, 0xFF
                    me.timer = 12
                elseif s.mode == 3 then
                    me.anim, me.anim_loaded = 10, 0xFF
                    me.timer = 20
                else
                    me.anim, me.anim_loaded = 3, 0xFF
                    me.timer = 18
                end
                me.phase_init = 4
                me:update_sprite_while_dimmed()
                return
            end

            if s.mode == 1 and s.sub_phase == 0 then
                s.wait_t += 1
                if s.count <= 0 or s.wait_t >= 200 then
                    s.sub_phase = 1
                    me.anim, me.anim_loaded = 6, 0xFF
                    me.timer = 5
                end
                me:update_sprite_while_dimmed()
                return
            elseif s.mode == 2 and s.sub_phase == 1 then
                s.wait_t += 1
                if s.count <= 0 or s.wait_t >= 200 then
                    s.sub_phase = 2
                    me.anim, me.anim_loaded = 6, 0xFF
                    me.timer = 3
                end
                me:update_sprite_while_dimmed()
                return
            end

            me.timer -= 1
            if me.timer > 0 then
                me:update_sprite_while_dimmed()
                return
            end

            if s.mode == 1 then
                if s.sub_phase == 1 then
                    s.sub_phase = 2
                    me.anim, me.anim_loaded = 0, 0xFF
                    me.timer = 30
                else
                    h.end_navi(me)
                    return
                end
            elseif s.mode == 2 then
                if s.sub_phase == 0 then
                    s.sub_phase = 1
                    s.wait_t = 0
                    local bm = battle.spawn(QUICK_BOOMERANG_KIND)
                    if bm then
                        bm.panel_x, bm.panel_y = me.panel_x + dir, me.panel_y
                        bm.alliance, bm.flip = side, me.flip
                        bm.element = 0
                        bm.run_while_dimmed = true
                        bm.related1 = me
                        bm:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                        ;(bm.state :: QuickBoomerangState).home_x = me.panel_x
                        s.count = 1
                    else
                        s.count = 0
                    end
                elseif s.sub_phase == 2 then
                    s.sub_phase = 3
                    me.anim, me.anim_loaded = 0, 0xFF
                    me.timer = 30
                else
                    h.end_navi(me)
                    return
                end
            elseif s.mode == 3 then
                if s.sub_phase == 0 then
                    s.sub_phase = 1
                    me.anim, me.anim_loaded = 11, 0xFF
                    me.timer = 2
                elseif s.sub_phase == 1 then
                    s.sub_phase = 2
                    local tx = me.panel_x + dir
                    h.dim_hitbox(me, {
                        panel_x = tx,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0x08_0000,
                        region = regions.single,
                        hit_effect = sparks.breaking,
                        target = collision.hits_navis,
                        self_type = collision.slash,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.play_sound(SFX.scissor_snip)
                    me.timer = 17
                elseif s.sub_phase == 2 then
                    s.sub_phase = 3
                    me.anim, me.anim_loaded = 0, 0xFF
                    me.timer = 30
                else
                    h.end_navi(me)
                    return
                end
            else
                -- FreezeMn: 18f anim 3 -> SFX 0x124 -> 30f -> aura -> 60f -> 8 icicles -> 120f -> anim 5 (7f) + 30f
                if s.sub_phase == 0 then
                    battle.play_sound(SFX.ice_encase)
                    s.sub_phase = 1
                    me.timer = 30
                elseif s.sub_phase == 1 then
                    h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x20_0000), FX.freeze_aura, side)
                    s.sub_phase = 2
                    me.timer = 60
                elseif s.sub_phase == 2 or s.sub_phase == 3 then
                    s.sub_phase = 3
                    if s.count < 8 then
                        local enemies = battle.alive_actors(opp_side)
                        if #enemies == 0 then
                            s.count = 8
                            s.sub_phase = 4
                            me.timer = 120
                        else
                            s.count += 1
                            local anchor = enemies[1]
                            for i = 2, #enemies do
                                if enemies[i].hp > anchor.hp then
                                    anchor = enemies[i]
                                end
                            end
                            local ex, ey = anchor.panel_x, anchor.panel_y
                            local cands: { number } = { ex }
                            for _, ox in { 1, -1 } do
                                local nx = ex + ox
                                if field.valid(nx, ey) then
                                    local np = field.panel(nx, ey)
                                    if
                                        np
                                        and np.alliance == opp_side
                                        and np.kind ~= "missing"
                                        and not bit32.btest(field.flags(nx, ey), 0x08000000)
                                    then
                                        table.insert(cands, nx)
                                    end
                                end
                            end
                            local ix = cands[(battle.rng_positive() % #cands) + 1]
                            local ic = battle.spawn(FREEZE_ICICLE_KIND)
                            if ic then
                                ic.panel_x, ic.panel_y = ix, ey
                                ic.alliance, ic.flip = side, me.flip
                                ic.element = 2 -- Aqua
                                ic.run_while_dimmed = true
                                ic:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                            end
                            if s.count >= 8 then
                                s.sub_phase = 4
                                me.timer = 120
                            else
                                me.timer = 20
                            end
                        end
                    end
                elseif s.sub_phase == 4 then
                    me.anim, me.anim_loaded = 5, 0xFF
                    s.sub_phase = 5
                    me.timer = 37
                else
                    h.end_navi(me)
                    return
                end
            end
            me:update_sprite_while_dimmed()
        end,
    },
}

local function pack1_hook(mode: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = h.spawn_navi_ctrl(PACK1_CTRL, user, spec)
        if o then
            (o.state :: Pack1State).mode = mode
        end
        return o
    end
end

local function simple_hook(kind: Kind): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        return h.spawn_navi_ctrl(kind, user, spec)
    end
end

local function make_navi_chip(
    code: string,
    elem: ElementName,
    rarity: number,
    mb: number,
    damage: number,
    hook: (user: Object, spec: DimmingChipSpec) -> Object?
): Chip
    return {
        codes = { code, "*" },
        element = elem,
        family = "summon",
        class = "mega",
        rarity = rarity,
        mb = mb,
        damage = damage,
        hit_param = 0,
        lockout = 0,
        flags = h.NAVI_FLAGS,
        dimming = hook,
    }
end

return {
    roll = make_navi_chip("R", "null", 2, 8, 60, roll_hook(30)),
    rollv2 = make_navi_chip("R", "null", 3, 24, 80, roll_hook(50)),
    rollv3 = make_navi_chip("R", "null", 4, 48, 100, roll_hook(80)),
    gutsman = make_navi_chip("G", "null", 2, 32, 50, simple_hook(GUTSMAN_CTRL)),
    gutsmanv2 = make_navi_chip("G", "null", 3, 48, 70, simple_hook(GUTSMAN_CTRL)),
    gutsmanv3 = make_navi_chip("G", "null", 4, 64, 90, simple_hook(GUTSMAN_CTRL)),
    protoman = make_navi_chip("B", "null", 2, 52, 120, simple_hook(PROTOMAN_CTRL)),
    protomnv2 = make_navi_chip("B", "null", 3, 64, 160, simple_hook(PROTOMAN_CTRL)),
    protomnv3 = make_navi_chip("B", "null", 4, 76, 200, simple_hook(PROTOMAN_CTRL)),
    airman = make_navi_chip("A", "null", 2, 16, 40, pack1_hook(1)),
    airmanv2 = make_navi_chip("A", "null", 3, 34, 70, pack1_hook(1)),
    airmanv3 = make_navi_chip("A", "null", 4, 72, 100, pack1_hook(1)),
    quickman = make_navi_chip("Q", "null", 2, 32, 50, pack1_hook(2)),
    quickmnv2 = make_navi_chip("Q", "null", 3, 56, 70, pack1_hook(2)),
    quickmnv3 = make_navi_chip("Q", "null", 4, 80, 100, pack1_hook(2)),
    cutman = make_navi_chip("C", "null", 2, 20, 150, pack1_hook(3)),
    cutmanv2 = make_navi_chip("C", "null", 3, 50, 200, pack1_hook(3)),
    cutmanv3 = make_navi_chip("C", "null", 4, 80, 300, pack1_hook(3)),
    shadoman = make_navi_chip("S", "null", 2, 64, 60, simple_hook(SHADOMAN_CTRL)),
    shadomnv2 = make_navi_chip("S", "null", 3, 80, 70, simple_hook(SHADOMAN_CTRL)),
    shadomnv3 = make_navi_chip("S", "null", 4, 96, 80, simple_hook(SHADOMAN_CTRL)),
    knightmn = make_navi_chip("K", "null", 2, 64, 160, simple_hook(KNIGHTMAN_CTRL)),
    knghtmnv2 = make_navi_chip("K", "null", 3, 80, 210, simple_hook(KNIGHTMAN_CTRL)),
    knghtmnv3 = make_navi_chip("K", "null", 4, 96, 260, simple_hook(KNIGHTMAN_CTRL)),
    magnetmn = make_navi_chip("M", "elec", 2, 48, 130, simple_hook(MAGNETMAN_CTRL)),
    magntmnv2 = make_navi_chip("M", "elec", 3, 64, 140, simple_hook(MAGNETMAN_CTRL)),
    magntmnv3 = make_navi_chip("M", "elec", 4, 80, 150, simple_hook(MAGNETMAN_CTRL)),
    freezemn = make_navi_chip("F", "aqua", 2, 64, 50, pack1_hook(4)),
    frzmanv2 = make_navi_chip("F", "aqua", 3, 80, 60, pack1_hook(4)),
    frzmanv3 = make_navi_chip("F", "aqua", 4, 96, 70, pack1_hook(4)),
}
