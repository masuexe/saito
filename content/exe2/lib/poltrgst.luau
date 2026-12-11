--!strict
-- EXE2 shared `Poltrgst` (`DimChip3C` `0x080C7B9C` / `ObstaclePoltrgstStateUpdate` `0x08084D18`) helper:
-- Used by all 14 AE2E Poltrgst-eligible obstacle classes (RockCube, PharaohStoneCube, Prism, Guardian,
-- Candle1..3, Wind, Fan, Anubis, PoisPhar, TimeBom1..3/+, BlkBomb, Meteor9..18, Remobit1..3, FrntSnsr/DblSnsr).
--
-- Exact AE2E behavior (`0x08084D18..0x08084F64`):
--   - Phase 1 (Lift): all eligible obstacles rise simultaneously over `32`f to `z = 64` (`0x40_0000`) with `SFX 0x93`.
--   - Phase 2 (Mutex): obstacles wait at `z = 64` until the single-throw mutex (`BattleFlag` bit `0x18`) is free.
--   - Phase 3 (Shake): the holder jitters `±3` px for `30`f, then picks a target panel at launch time:
--       1. Random enemy-actor panel (excluding own panel),
--       2. Fallback: random opponent-territory panel,
--       3. Fallback: random panel on field.
--   - Phase 4 (Fly): flies linearly at `8 px/f` to `(tx, ty, z=0)`, deals `200` Null non-Break dim-active damage
--     (`self_idx=0x09`, `vuln_idx=0x03`, `hit_fx=0x11` `0c-01:1`, `hit_mod=3`), sets `hp = 0`, restores original
--     `alliance`, releases the mutex & lifted count, and calls the obstacle's native destruction callback.

local api = require("../rules/api")
local collision = require("../rules/collision")
local hitbox = require("./hitbox")
local regions = require("@exelib/regions")
local sparks = require("./sparks")

local poltrgst = {}

local LIFT_SOUND = asset.sound("fade") -- SFX 0x93
local THROW_HEIGHT = 0x40_0000 -- 64 px
local LIFT_TICKS = 32
local SHAKE_TICKS = 30
local FLY_SPEED_PX = 8

export type PoltrgstState = {
    pg_phase: number,
    pg_timer: number,
    pg_orig_side: number,
    pg_tx: number,
    pg_ty: number,
    pg_ox: number,
    pg_oz: number,
    pg_vx: number,
    pg_vy: number,
    pg_vz: number,
}

function poltrgst.mixin(schema_tbl: StateSchema): StateSchema
    schema_tbl.pg_phase = "u8"
    schema_tbl.pg_timer = "u8"
    schema_tbl.pg_orig_side = "u8"
    schema_tbl.pg_tx = "u8"
    schema_tbl.pg_ty = "u8"
    schema_tbl.pg_ox = "i32"
    schema_tbl.pg_oz = "i32"
    schema_tbl.pg_vx = "i32"
    schema_tbl.pg_vy = "i32"
    schema_tbl.pg_vz = "i32"
    return schema_tbl
end

local function isqrt(n: number): number
    if n <= 0 then
        return 0
    end
    local x = n
    local y = math.floor((x + 1) / 2)
    while y < x do
        x = y
        y = math.floor((x + math.floor(n / x)) / 2)
    end
    return x
end

local function pick_target(thrower_side: number, self_x: number, self_y: number): (number, number)
    local opp_side = bit32.bxor(thrower_side, 1)
    local actor_panels: { { number } } = {}
    for _, actor in battle.alive_actors(opp_side) do
        if actor.panel_x ~= self_x or actor.panel_y ~= self_y then
            table.insert(actor_panels, { actor.panel_x, actor.panel_y })
        end
    end
    if #actor_panels > 0 then
        local chosen = actor_panels[(battle.rng() % #actor_panels) + 1]
        return chosen[1], chosen[2]
    end
    local opp_panels: { { number } } = {}
    for x = 1, 6 do
        for y = 1, 3 do
            local p = field.panel(x, y)
            if p and p.alliance ~= thrower_side then
                table.insert(opp_panels, { x, y })
            end
        end
    end
    if #opp_panels > 0 then
        local chosen = opp_panels[(battle.rng() % #opp_panels) + 1]
        return chosen[1], chosen[2]
    end
    return (battle.rng() % 6) + 1, (battle.rng() % 3) + 1
end

function poltrgst.cleanup(s: any)
    local st = s :: PoltrgstState
    if st.pg_phase >= 1 and st.pg_phase <= 4 then
        if st.pg_phase == 3 or st.pg_phase == 4 then
            api.poltrgst_set_busy(false)
        end
        api.poltrgst_dec_lifted()
        st.pg_phase = 5
    end
end

function poltrgst.step(me: Object, s: any, can_lift: boolean, on_impact: (Object, any) -> ()): boolean
    local st = s :: PoltrgstState
    if st.pg_phase == 0 then
        if can_lift and battle.dimmed() and api.poltrgst_active() and me.hp > 0 then
            st.pg_phase = 1
            st.pg_orig_side = me.alliance
            me.alliance = api.poltrgst_side()
            st.pg_timer = LIFT_TICKS
            st.pg_vz = int.i32(math.floor((THROW_HEIGHT - me.pos.z) / LIFT_TICKS))
            if me.has_collision then
                me.collision:set_region(nil)
            end
            me:unreserve_panel(me.future_panel_x, me.future_panel_y)
            me.visible = true
            battle.play_sound(LIFT_SOUND)
            api.poltrgst_inc_lifted()
            return true
        end
        return false
    end

    if battle.over() then
        poltrgst.cleanup(s)
        me.alliance = st.pg_orig_side
        me.hp = 0
        on_impact(me, s)
        return true
    end

    if st.pg_phase == 1 then
        me.pos = Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + st.pg_vz))
        st.pg_timer -= 1
        if st.pg_timer == 0 then
            me.pos = Vec3.new(me.pos.x, me.pos.y, THROW_HEIGHT)
            st.pg_phase = 2
        end
        return true
    end

    if st.pg_phase == 2 then
        if not api.poltrgst_busy() then
            api.poltrgst_set_busy(true)
            st.pg_phase = 3
            st.pg_timer = SHAKE_TICKS
            st.pg_ox = me.pos.x
            st.pg_oz = me.pos.z
        end
        return true
    end

    if st.pg_phase == 3 then
        st.pg_timer -= 1
        if st.pg_timer > 0 then
            local jx = ((battle.rng() % 7) - 3) * 0x1_0000
            local jz = ((battle.rng() % 7) - 3) * 0x1_0000
            me.pos = Vec3.new(int.i32(st.pg_ox + jx), me.pos.y, int.i32(st.pg_oz + jz))
        else
            me.pos = Vec3.new(st.pg_ox, me.pos.y, st.pg_oz)
            local tx, ty = pick_target(me.alliance, me.panel_x, me.panel_y)
            st.pg_tx = tx
            st.pg_ty = ty
            local tx_pos, ty_pos = field.center(tx, ty)
            local dx_px = math.floor((tx_pos - me.pos.x) / 65536)
            local dy_px = math.floor((ty_pos - me.pos.y) / 65536)
            local dist_px = isqrt(dx_px * dx_px + dy_px * dy_px)
            local ticks = math.max(1, math.floor(dist_px / FLY_SPEED_PX))
            if ticks > 255 then
                ticks = 255
            end
            st.pg_vx = int.i32(math.floor((tx_pos - me.pos.x) / ticks))
            st.pg_vy = int.i32(math.floor((ty_pos - me.pos.y) / ticks))
            st.pg_vz = int.i32(math.floor(me.pos.z / ticks))
            st.pg_timer = ticks
            st.pg_phase = 4
        end
        return true
    end

    if st.pg_phase == 4 then
        me.pos = Vec3.new(int.i32(me.pos.x + st.pg_vx), int.i32(me.pos.y + st.pg_vy), int.i32(me.pos.z - st.pg_vz))
        st.pg_timer -= 1
        if st.pg_timer == 0 then
            me.panel_x = st.pg_tx
            me.panel_y = st.pg_ty
            local lx, ly = field.center(st.pg_tx, st.pg_ty)
            me.pos = Vec3.new(lx, ly, 0)
            hitbox.dim(me, {
                panel_x = st.pg_tx,
                panel_y = st.pg_ty,
                z = 0,
                region = regions.single,
                element = 0,
                damage = 200,
                stamina = 0,
                hit_mod = 3,
                self_type = collision.attack,
                target = collision.hits_navis,
                hit_effect = sparks.poltrgst,
            })
            me.alliance = st.pg_orig_side
            api.poltrgst_set_busy(false)
            api.poltrgst_dec_lifted()
            st.pg_phase = 5
            me.hp = 0
            on_impact(me, s)
        end
        return true
    end

    return true
end

return poltrgst
