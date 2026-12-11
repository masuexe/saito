--!strict
-- EXE2 Mega Navi Chips Part 1A: Roll V1-V3 and GutsMan V1-V3 (`ChipTable[194..=199]`).
-- Verified instruction-by-instruction against `AE2E` (`bn2.gba`).

local h = require("./helpers")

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
}
