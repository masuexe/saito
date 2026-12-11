--!strict
-- EXE2 Mega Navi Chips Part 2 + All 4 Giga Gospel Breath Chips (`ChipTable[224..=250, 261..=265]`, 32 chips).
-- Verified instruction-by-instruction against `AE2E` (`bn2.gba`).

local h = require("./helpers")
local bosses = require("./part2_bosses")
local effects = require("./part2_effects")

local SPR, FX, SFX = h.SPR, h.FX, h.SFX
local PHARAOH_COFFIN_KIND = bosses.PHARAOH_COFFIN_KIND
local GOSPEL_CTRL = bosses.GOSPEL_CTRL

type GospelState = { elem: number, stage: number, sfx_t: number, pal_t: number, pal_idx: number }

-- =============================================================================
-- 9. Shared Pack2 Controller (`HeatMan`, `ToadMan`, `ThunMan`, `SnakeMan`, `GateMan`,
--    `GateSP`, `PlanetMn`, `NapalmMn`, `PharoMan`, `Bass`):
-- =============================================================================
type Pack2State = {
    mode: number,
    param: number,
    step_n: number,
    max_steps: number,
    sub_phase: number,
    a1: number,
    a2: number,
    a3: number,
    a4: number,
    a5: number,
    active_snakes: number,
    hole_mask: number,
}

local PACK2_SPRITES: { [number]: SpriteAsset } = {
    [1] = SPR.heatman,
    [2] = SPR.toadman,
    [3] = SPR.thunderman,
    [4] = SPR.snakeman,
    [5] = SPR.gateman,
    [6] = SPR.gateman,
    [7] = SPR.planetman,
    [8] = SPR.napalmman,
    [9] = SPR.pharaohman,
    [10] = SPR.bass,
}

local planetman_warp_in = h.appear_warp(SPR.planetman, false, "ground")
local pharaohman_warp_in = h.appear_warp(SPR.pharaohman, false, "ground")
local pack2_warp_out = h.leave_warp()
local pack2_leave_3 = h.leave_anim(3)
local pack2_leave_4 = h.leave_anim(4)

local PACK2_CTRL = new.kind {
    id = "navis/pack2-controller",
    pool = "effect",
    state = {
        mode = "u8",
        param = "u8",
        step_n = "u8",
        max_steps = "u8",
        sub_phase = "u8",
        a1 = "u8",
        a2 = "u8",
        a3 = "u8",
        a4 = "u8",
        a5 = "u8",
        active_snakes = "u8",
        hole_mask = "u32",
    },
    update = h.navi_phases {
        name = "NaviPack2",
        appear = function(me: Object): boolean
            local s = me.state :: Pack2State
            if s.mode == 7 then
                return planetman_warp_in(me)
            elseif s.mode == 9 then
                return pharaohman_warp_in(me)
            end
            local sp = PACK2_SPRITES[s.mode] or SPR.gateman
            if me.phase_init == 0 then
                local shd: "ground" | "with_sprite" = if s.mode == 4 then "with_sprite" else "ground"
                h.begin_navi(me, sp, false, shd, SFX.navi_appear)
                if s.mode == 1 then
                    h.spawn_companion(me, h.COMPANION.HEATMAN_BACK)
                elseif s.mode == 2 then
                    h.spawn_companion(me, h.COMPANION.TOADMAN_LILYPAD)
                    me.anim, me.anim_loaded = 4, 0xFF
                elseif s.mode == 3 then
                    h.spawn_companion(me, h.COMPANION.THUNDERMAN_CLOUD)
                elseif s.mode == 4 then
                    h.spawn_companion(me, h.COMPANION.SNAKEMAN_POT)
                    me.anim, me.anim_loaded = 4, 0xFF
                elseif s.mode == 5 or s.mode == 6 then
                    -- AE2E `Act4C` (`0x080A17EA`) / `Act4D` (`0x080A1A4A`): GateMan warp-in `anim 4` (5f) -> `anim 0` (idle)
                    me.anim, me.anim_loaded = 4, 0xFF
                elseif s.mode == 8 then
                    me.anim, me.anim_loaded = 4, 0xFF
                elseif s.mode == 10 then
                    h.spawn_companion(me, h.COMPANION.BASS_CAPE)
                    me.anim, me.anim_loaded = 4, 0xFF
                end
                if s.mode ~= 4 then
                    h.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), FX.warp, me.alliance)
                end
                me.timer = 0
                me.phase_init = 4
            end
            if
                (s.mode == 2 and me.timer == 3)
                or (s.mode == 4 and me.timer == 6)
                or ((s.mode == 5 or s.mode == 6 or s.mode == 8) and me.timer == 5)
                or (s.mode == 10 and me.timer == 4)
            then
                me.anim, me.anim_loaded = 0, 0xFF
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            return me.timer >= (if s.mode == 4 then 36 else 20)
        end,
        leave = function(me: Object): boolean
            local s = me.state :: Pack2State
            if s.mode == 1 or s.mode == 3 or s.mode == 7 or s.mode == 9 then
                return pack2_warp_out(me)
            elseif s.mode == 4 then
                if me.phase_init == 0 then
                    me.anim, me.anim_loaded = 3, 0xFF
                    me.timer = 0
                    me.phase_init = 4
                end
                if me.timer == 6 then
                    me.visible = false
                end
                if me.visible then
                    me:update_sprite_while_dimmed()
                end
                me.timer += 1
                return me.timer >= 21
            elseif s.mode == 8 or s.mode == 10 then
                return pack2_leave_4(me)
            end
            return pack2_leave_3(me)
        end,
        effect = function(me: Object)
            local s = me.state :: Pack2State
            local side = me.alliance
            local opp_side = bit32.bxor(side, 1)
            local dir = if side == 0 then 1 else -1

            if me.phase_init == 0 then
                s.step_n = 0
                s.sub_phase = 0
                s.active_snakes = 0
                s.hole_mask = 0
                if s.mode == 1 then
                    -- AE2E `Act30_HeatMan` (`0x08098E60`): plays `anim 3` (`86`t), spawns `1-3-3` cone at `t = 17, 27, 37`,
                    -- returns to `anim 0` at `t = 86` and holds `50`f (`0x08098EB2`).
                    -- `s.a1` tracks whether column 1 `(x + dir, y)` was solid (hole there blocks entire cone).
                    me.anim, me.anim_loaded = 3, 0xFF
                    s.a1 = 0
                    s.a2 = 0 -- total attack ticks elapsed
                    s.max_steps = 3
                    me.timer = 1
                elseif s.mode == 2 then
                    -- AE2E `Act22_ToadMan` (`0x08093EFA`): `anim 7` (9f windup) -> `anim 8` (singing loop) -> `anim 9` (8f end)
                    me.anim, me.anim_loaded = 7, 0xFF
                    s.max_steps = 1
                    me.timer = 9
                elseif s.mode == 3 then
                    -- ThunMan (`Act38` `0x0809B5C4`): aborts if `x + 3*dir` is off-grid; `anim 3` (5f) -> `anim 4` (cast) -> `anim 5` (5f)
                    local tx = me.panel_x + 3 * dir
                    if tx < 1 or tx > 6 then
                        h.end_navi(me)
                        return
                    end
                    me.anim, me.anim_loaded = 3, 0xFF
                    s.a1 = tx
                    s.max_steps = 3
                    me.timer = 5
                elseif s.mode == 4 then
                    -- SnakeMan Phase 1: collect ALL unoccupied Broken OR Missing holes on user's OWN territory
                    -- (up to 17 holes, waves of up to 3, excluding panels occupied by any actor/obstacle).
                    local mask = 0
                    for col_idx = 0, 5 do
                        local x = if side == 0 then (6 - col_idx) else (1 + col_idx)
                        for y = 1, 3 do
                            local p = field.panel(x, y)
                            if
                                p
                                and p.alliance == side
                                and (p.kind == "broken" or p.kind == "missing")
                                and h.panel_unoccupied_any_kind(x, y)
                            then
                                mask = bit32.bor(mask, bit32.lshift(1, col_idx * 3 + (y - 1)))
                            end
                        end
                    end
                    s.active_snakes = 0
                    s.hole_mask = mask
                    me.timer = 1
                elseif s.mode == 5 then
                    -- GateMan V1..V3 (`Act4C` `0x080A1850`): opens chest `anim 5` (`0x113`), waits 6f + 1f, dispatches 3/4/5 soldiers!
                    me.anim, me.anim_loaded = 5, 0xFF
                    battle.play_sound(SFX.aura_strip)
                    s.max_steps = s.param
                    s.sub_phase = 0
                    me.timer = 7
                elseif s.mode == 6 then
                    -- GateSP (`Act4D` `0x080A1AB2`): opens chest `anim 5` (8f, `0x113`), extends `"10-57"` `anim 0` barrel (`30`f), fires ball!
                    me.anim, me.anim_loaded = 5, 0xFF
                    battle.play_sound(SFX.aura_strip)
                    s.max_steps = 1
                    s.sub_phase = 0
                    me.timer = 8
                elseif s.mode == 7 then
                    -- PlanetMan: locks target center `(tx, ty)`, plays `SFX 0x98` at `16`f in (`timer == 4` remaining)
                    local tx, ty = me.panel_x, me.panel_y
                    for _, opp in battle.alive_actors(opp_side) do
                        if (opp.panel_x - me.panel_x) * dir > 0 then
                            tx, ty = opp.panel_x, opp.panel_y
                            break
                        end
                    end
                    s.a1, s.a2 = tx, ty
                    local cx, cy = field.center(tx, ty)
                    h.dim_effect(Vec3.new(cx, cy, 0), FX.lock_on, side)
                    s.max_steps = 1
                    me.timer = 16
                elseif s.mode == 8 then
                    -- NapalmMan: shuffle panels in `x + 2*dir .. x + 4*dir`, cap at `5` shells!
                    local cands: { number } = {}
                    for d = 2, 4 do
                        local px = me.panel_x + d * dir
                        if px >= 1 and px <= 6 then
                            for py = 1, 3 do
                                local p = field.panel(px, py)
                                if p and p.kind ~= "missing" then
                                    table.insert(cands, px * 16 + py)
                                end
                            end
                        end
                    end
                    for i = #cands, 2, -1 do
                        local j = (battle.rng_positive() % i) + 1
                        cands[i], cands[j] = cands[j], cands[i]
                    end
                    local n = math.min(#cands, 5)
                    if n == 0 then
                        h.end_navi(me)
                        return
                    end
                    s.max_steps = n
                    s.a1 = cands[1] or 0
                    s.a2 = cands[2] or 0
                    s.a3 = cands[3] or 0
                    s.a4 = cands[4] or 0
                    s.a5 = cands[5] or 0
                    -- AE2E `Act54_NapalmMan` (`0x080A3574`): `anim 7` (20f aim) -> `anim 8` (fire per shell)
                    me.anim, me.anim_loaded = 7, 0xFF
                    me.timer = 20
                elseif s.mode == 9 then
                    -- PharaohMan: coffin at `(x + dir, y)` fizzles if off-grid, hole, or occupied!
                    local cx, cy = me.panel_x + dir, me.panel_y
                    if not h.panel_free_for_navi(me, cx, cy, true) then
                        if field.valid(cx, cy) then
                            local wx, wy = field.center(cx, cy)
                            h.dim_effect(Vec3.new(wx, wy, 0), FX.splash, side)
                        end
                        h.end_navi(me)
                        return
                    end
                    s.a1, s.a2 = cx, cy
                    s.a3 = 0
                    local cf = battle.spawn(PHARAOH_COFFIN_KIND)
                    if cf then
                        cf.related1 = me
                        cf.panel_x, cf.panel_y = cx, cy
                        cf.alliance, cf.flip = side, me.flip
                        cf.run_while_dimmed = true
                        me.related2 = cf
                    end
                    local r = battle.rng_positive() % 16
                    local laser_cap = 12 - s.param -- V1=12, V2=11, V3=10
                    if r < laser_cap then
                        s.sub_phase = 1 -- Laser (`240/270/300` Null)
                        s.max_steps = 1
                    elseif r < 14 then
                        s.sub_phase = 2 -- 2 Mummy Rattons (`100` Null, `20` HP)
                        s.max_steps = 2
                    else
                        s.sub_phase = 3 -- Pharaoh Stone Cube (`100` Null + `100` HP obstacle)
                        s.max_steps = 1
                    end
                    me.timer = 91
                else
                    -- Bass V1/V2/V3 (`Act3F` `0x0809DAB2`): `anim 5` (`9`f) -> `Eff2E` `60`f charge -> `anim 7` (`15`f) -> `anim 8` (`20` waves)
                    me.anim, me.anim_loaded = 5, 0xFF
                    s.sub_phase = 0
                    s.max_steps = 20
                    me.timer = 9
                end
                me.phase_init = 4
                return
            end

            me.timer -= 1
            if me.timer > 0 then
                me:update_sprite_while_dimmed()
                return
            end

            effects.step(me, s, side, opp_side, dir)
        end,
    },
}

local function pack2_hook(mode: number, param: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = h.spawn_navi_ctrl(PACK2_CTRL, user, spec)
        if o then
            local s = o.state :: Pack2State
            s.mode = mode
            s.param = param
        end
        return o
    end
end

local function gospel_hook(elem: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = h.spawn_navi_ctrl(GOSPEL_CTRL, user, spec)
        if o then
            (o.state :: GospelState).elem = elem
        end
        return o
    end
end

local function make_navi_chip(
    code: string,
    elem: ElementName,
    cls: "mega" | "giga",
    rarity: number,
    mb: number,
    damage: number,
    hook: (user: Object, spec: DimmingChipSpec) -> Object?
): Chip
    return {
        codes = { code, "*" },
        element = elem,
        family = "summon",
        class = cls,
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
    heatman = make_navi_chip("H", "fire", "mega", 2, 64, 100, pack2_hook(1, 0)),
    heatmanv2 = make_navi_chip("H", "fire", "mega", 3, 80, 130, pack2_hook(1, 0)),
    heatmanv3 = make_navi_chip("H", "fire", "mega", 4, 96, 160, pack2_hook(1, 0)),
    toadman = make_navi_chip("T", "elec", "mega", 2, 28, 100, pack2_hook(2, 0)),
    toadmanv2 = make_navi_chip("T", "elec", "mega", 3, 48, 140, pack2_hook(2, 0)),
    toadmanv3 = make_navi_chip("T", "elec", "mega", 4, 68, 180, pack2_hook(2, 0)),
    thunman = make_navi_chip("T", "elec", "mega", 2, 30, 80, pack2_hook(3, 0)),
    thunmanv2 = make_navi_chip("T", "elec", "mega", 3, 60, 130, pack2_hook(3, 0)),
    thunmanv3 = make_navi_chip("T", "elec", "mega", 4, 90, 180, pack2_hook(3, 0)),
    snakeman = make_navi_chip("S", "wood", "mega", 2, 25, 30, pack2_hook(4, 0)),
    snakemnv2 = make_navi_chip("S", "wood", "mega", 3, 50, 40, pack2_hook(4, 0)),
    snakemnv3 = make_navi_chip("S", "wood", "mega", 4, 75, 50, pack2_hook(4, 0)),
    gateman = make_navi_chip("G", "null", "mega", 2, 24, 40, pack2_hook(5, 3)),
    gatemanv2 = make_navi_chip("G", "null", "mega", 3, 40, 40, pack2_hook(5, 4)),
    gatemanv3 = make_navi_chip("G", "null", "mega", 4, 56, 40, pack2_hook(5, 5)),
    gatesp = make_navi_chip("G", "null", "mega", 4, 50, 300, pack2_hook(6, 0)),
    planetmn = make_navi_chip("P", "wood", "mega", 4, 64, 70, pack2_hook(7, 0)),
    plnetmnv2 = make_navi_chip("P", "wood", "mega", 4, 80, 80, pack2_hook(7, 0)),
    plnetmnv3 = make_navi_chip("P", "wood", "mega", 4, 96, 90, pack2_hook(7, 0)),
    napalmmn = make_navi_chip("N", "fire", "mega", 4, 48, 220, pack2_hook(8, 0)),
    naplmmnv2 = make_navi_chip("N", "fire", "mega", 4, 64, 240, pack2_hook(8, 0)),
    naplmmnv3 = make_navi_chip("N", "fire", "mega", 4, 80, 260, pack2_hook(8, 0)),
    pharoman = make_navi_chip("P", "null", "mega", 4, 32, 240, pack2_hook(9, 0)),
    pharomnv2 = make_navi_chip("P", "null", "mega", 4, 48, 270, pack2_hook(9, 1)),
    pharomnv3 = make_navi_chip("P", "null", "mega", 4, 64, 300, pack2_hook(9, 2)),
    bass = make_navi_chip("F", "null", "mega", 4, 96, 50, pack2_hook(10, 0)),
    bassv2 = make_navi_chip("F", "null", "mega", 4, 96, 60, pack2_hook(10, 1)),
    bassv3 = make_navi_chip("X", "null", "mega", 4, 96, 70, pack2_hook(10, 2)),
    -- 4 Giga Gospel Breath Chips (`ChipTable[261..=264]`)
    firegspl = make_navi_chip("X", "fire", "giga", 4, 96, 600, gospel_hook(1)),
    aquagspl = make_navi_chip("X", "aqua", "giga", 4, 96, 600, gospel_hook(2)),
    elecgspl = make_navi_chip("X", "elec", "giga", 4, 96, 600, gospel_hook(3)),
    woodgspl = make_navi_chip("X", "wood", "giga", 4, 96, 600, gospel_hook(4)),
}
