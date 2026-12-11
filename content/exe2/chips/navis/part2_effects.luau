--!strict
-- EXE2 Pack2 Navi per-mode effect stepping (HeatMan..Bass).

local h = require("./helpers")
local proj = require("./part2_projectiles")
local bosses = require("./part2_bosses")
local statuses = require("../../rules/status")

local SPR, FX, SFX = h.SPR, h.FX, h.SFX
local collision, regions, sparks = h.collision, h.regions, h.sparks

local HEATMAN_PILLAR_KIND = proj.HEATMAN_PILLAR_KIND
local TOAD_NOTE_KIND = proj.TOAD_NOTE_KIND
local SNAKE_HOLE_KIND = proj.SNAKE_HOLE_KIND
local GATEMAN_SOLDIER_KIND = proj.GATEMAN_SOLDIER_KIND
local GATESP_BALL_KIND = proj.GATESP_BALL_KIND
local GATESP_BARREL_FX = proj.GATESP_BARREL_FX
local PLANET_ORB_KIND = proj.PLANET_ORB_KIND
local NAPALM_SHELL_KIND = proj.NAPALM_SHELL_KIND

local MUMMY_RATTON_KIND = bosses.MUMMY_RATTON_KIND
local PHARAOH_CUBE_KIND = bosses.PHARAOH_CUBE_KIND
local BASS_WAVE_KIND = bosses.BASS_WAVE_KIND
local PHARAOH_COFFIN_KIND = bosses.PHARAOH_COFFIN_KIND
local PHARAOH_LASER_KIND = bosses.PHARAOH_LASER_KIND
local BASS_CHARGE_KIND = bosses.BASS_CHARGE_KIND

type ToadNoteState = { tick: number, has_lock: boolean, lock_side: number, lock_slot: number }
type PlanetOrbState = { sub: number, tx: number, ty: number, vx: number, vy: number, sliding: boolean, arrived: boolean }
type NapalmShellState = { tx: number, ty: number, vx: number, vy: number, vz: number }
type PharaohCoffinState = { stage: number, vz: number, close_now: boolean }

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

local effects = {}

function effects.step(me: Object, s: Pack2State, side: number, opp_side: number, dir: number)
    if s.mode == 1 then
        -- HeatMan (`Act30` `0x08098E70..0x08098EC8` + `Atk53` `0x080AFA08`):
        -- `anim 3` (`86`t) with `1 -> 3 -> 3` flame pillars at `t = 17, 27, 37`, then `anim 0` for `50`f.
        s.a2 += 1
        local t = s.a2
        if t == 17 or (s.a1 == 1 and (t == 27 or t == 37)) then
            local col_step = if t == 17 then 1 elseif t == 27 then 2 else 3
            local cx = me.panel_x + col_step * dir
            if cx >= 1 and cx <= 6 then
                local y_min = if col_step == 1 then me.panel_y elseif col_step == 2 then math.max(1, me.panel_y - 1) else 1
                local y_max = if col_step == 1 then me.panel_y elseif col_step == 2 then math.min(3, me.panel_y + 1) else 3
                local any_hit = false
                for py = y_min, y_max do
                    if field.solid(cx, py) then
                        any_hit = true
                        local pl = battle.spawn(HEATMAN_PILLAR_KIND)
                        if pl then
                            pl.panel_x, pl.panel_y = cx, py
                            pl.alliance, pl.flip = side, me.flip
                            pl.element = 1 -- Fire
                            pl.run_while_dimmed = true
                            pl:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                        end
                    end
                end
                if any_hit then
                    if col_step == 1 then
                        s.a1 = 1
                    end
                    battle.play_sound(SFX.heat_pillar)
                end
            end
        elseif t == 86 then
            me.anim, me.anim_loaded = 0, 0xFF
        elseif t >= 136 then
            h.end_navi(me)
            return
        end
        me.timer = 1
    elseif s.mode == 2 then
        -- ToadMan (`Act22` `0x08093F10`): `anim 8` singing -> spawn `45°` cone homing note -> `anim 9` end
        if s.step_n == 0 then
            s.step_n = 1
            me.anim, me.anim_loaded = 8, 0xFF
            me.timer = 10
        elseif s.step_n == 1 then
            s.step_n = 2
            s.a1 = 0
            local sx = me.panel_x + dir
            if field.valid(sx, me.panel_y) then
                local best_idx = 0
                local best_dx = 99
                for i, opp in battle.alive_actors(opp_side) do
                    local dx = (opp.panel_x - me.panel_x) * dir
                    local dy = math.abs(opp.panel_y - me.panel_y)
                    if dx > 0 and dy <= dx and dx < best_dx then
                        best_dx = dx
                        best_idx = i
                    end
                end
                local sy = me.panel_y
                if best_idx > 0 then
                    local tgt = battle.alive_actors(opp_side)[best_idx]
                    if tgt then
                        if tgt.panel_y > sy then
                            sy += 1
                        elseif tgt.panel_y < sy then
                            sy -= 1
                        end
                    end
                end
                local note = battle.spawn(TOAD_NOTE_KIND)
                if note and note.active then
                    note.related1 = me
                    note.panel_x, note.panel_y = sx, sy
                    note.alliance, note.flip = side, me.flip
                    note.element = 3 -- Elec
                    note.run_while_dimmed = true
                    note:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                    local ns = note.state :: ToadNoteState
                    ns.has_lock = best_idx > 0
                    ns.lock_side = opp_side
                    ns.lock_slot = best_idx
                    s.active_snakes = 1
                end
            end
            me.timer = 1
        elseif s.step_n == 2 then
            s.a1 += 1
            if (s.a1 < 40 or s.active_snakes > 0) and s.a1 < 120 then
                me.timer = 1
            else
                s.step_n = 3
                me.anim, me.anim_loaded = 9, 0xFF
                me.timer = 8
            end
        else
            me.anim, me.anim_loaded = 0, 0xFF
            h.end_navi(me)
            return
        end
    elseif s.mode == 3 then
        -- ThunMan (`Act38` `0x0809B5D6`): `anim 4` lightning cast (3 bolts, 20f apart) -> `anim 5` (5f recover) -> `anim 0` (30f hold)
        if s.sub_phase == 0 then
            s.sub_phase = 1
            me.anim, me.anim_loaded = 4, 0xFF
        end
        if s.sub_phase == 1 then
            s.step_n += 1
            if s.step_n <= 3 then
                local tx = s.a1
                local py = s.step_n
                field.highlight(tx, py)
                local wx, wy = field.center(tx, py)
                h.dim_effect(Vec3.new(wx, wy, 0), FX.thunder_bolt, side)
                -- AE2E `Atk5D_ThunderManBolt` (`0x080B11D8`, Mask `0x33 = 0x80010020`):
                -- inflicts 180f Step-Shock (`obj+0x2E |= 0x1000`, not EXE6 Bubble).
                h.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = py,
                    element = 3, -- Elec
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.elec,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                    bug = 0x20,
                })
                field.break_empty(tx, py)
                battle.play_sound(SFX.lightning)
                me.timer = 20
            else
                s.sub_phase = 2
                me.anim, me.anim_loaded = 5, 0xFF
                me.timer = 5
            end
        elseif s.sub_phase == 2 then
            s.sub_phase = 3
            me.anim, me.anim_loaded = 0, 0xFF
            me.timer = 30
        else
            h.end_navi(me)
            return
        end
    elseif s.mode == 4 then
        -- SnakeMan (`Act2A` `0x08096704..0x080968B0`):
        --   sub_phase 0: spawn hole snakes up to 3/wave, sync on `active_snakes == 0`, start `anim 3` (`6`f) duck
        --   sub_phase 1: teleport + hide SnakeMan + pot `anim 2` + `23`f wait
        --   sub_phase 2: reveal + `anim 8` (`5`f, `SFX 0x89`, hits on ticks 1, 2, 4)
        --   sub_phase 3: tick `anim 8` (`1..5`) -> `anim 9` loop `40`f
        --   sub_phase 4: `anim 10` (`5`f) -> restore pot `anim 0` -> end
        if s.sub_phase == 0 then
            if s.active_snakes > 0 then
                me.timer = 1
                me:update_sprite_while_dimmed()
                return
            end
            if s.hole_mask ~= 0 then
                local wave = 0
                for bit_idx = 0, 17 do
                    if wave >= 3 then
                        break
                    end
                    local bit = bit32.lshift(1, bit_idx)
                    if bit32.btest(s.hole_mask, bit) then
                        s.hole_mask = bit32.band(s.hole_mask, bit32.bnot(bit))
                        local col_idx = math.floor(bit_idx / 3)
                        local hx = if side == 0 then (6 - col_idx) else (1 + col_idx)
                        local hy = (bit_idx % 3) + 1
                        local sn = battle.spawn(SNAKE_HOLE_KIND)
                        if sn then
                            sn.related1 = me
                            sn.panel_x, sn.panel_y = hx, hy
                            sn.alliance, sn.flip = side, me.flip
                            sn.element = 4
                            sn.run_while_dimmed = true
                            sn:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                            s.active_snakes += 1
                        end
                        wave += 1
                    end
                end
                me.timer = 1
                me:update_sprite_while_dimmed()
                return
            end
            -- Phase 2 target priority: `(min |dy|, min |dx|, min ey)`.
            -- Pot teleport (`forbid = 0x3E100080`): allows enemy territory and Broken/Missing panels!
            local enemies: { Object } = {}
            for _, opp in battle.alive_actors(opp_side) do
                table.insert(enemies, opp)
            end
            table.sort(enemies, function(a: Object, b: Object): boolean
                local ady = math.abs(a.panel_y - me.panel_y)
                local bdy = math.abs(b.panel_y - me.panel_y)
                if ady ~= bdy then
                    return ady < bdy
                end
                local adx = math.abs(a.panel_x - me.panel_x)
                local bdx = math.abs(b.panel_x - me.panel_x)
                if adx ~= bdx then
                    return adx < bdx
                end
                return a.panel_y < b.panel_y
            end)
            local px, py = 0, 0
            for _, opp in enemies do
                for _, d in { 3, 2, 1 } do
                    local cand_x = opp.panel_x - d * dir
                    local cand_y = opp.panel_y
                    if h.panel_unoccupied_any_kind(cand_x, cand_y) then
                        px, py = cand_x, cand_y
                        break
                    end
                end
                if px ~= 0 then
                    break
                end
            end
            if px == 0 then
                h.end_navi(me)
                return
            end
            s.a1, s.a2 = px, py
            me.anim, me.anim_loaded = 3, 0xFF
            s.sub_phase = 1
            me.timer = 6
        elseif s.sub_phase == 1 then
            h.move_navi(me, s.a1, s.a2)
            me.visible = false
            local pot = me.related2
            if pot and pot.active then
                pot.anim, pot.anim_loaded = 2, 0xFF
            end
            s.sub_phase = 2
            me.timer = 23
        elseif s.sub_phase == 2 then
            me.visible = true
            me.anim, me.anim_loaded = 8, 0xFF
            battle.play_sound(SFX.snake_shot)
            s.sub_phase = 3
            s.step_n = 0
            s.a3 = 0
            me.timer = 1
        elseif s.sub_phase == 3 then
            s.step_n += 1
            if s.step_n == 1 or s.step_n == 2 or s.step_n == 4 then
                s.a3 += 1
                local sx = me.panel_x + s.a3 * dir
                local sy = me.panel_y
                if field.valid(sx, sy) then
                    h.dim_hitbox(me, {
                        panel_x = sx,
                        panel_y = sy,
                        element = 4, -- Wood
                        z = 0x08_0000,
                        region = regions.single,
                        hit_effect = sparks.wood,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 1,
                    })
                end
            end
            if s.step_n < 5 then
                me.timer = 1
            else
                me.anim, me.anim_loaded = 9, 0xFF
                s.sub_phase = 4
                me.timer = 40
            end
        elseif s.sub_phase == 4 then
            me.anim, me.anim_loaded = 10, 0xFF
            s.sub_phase = 5
            me.timer = 5
        else
            local pot = me.related2
            if pot and pot.active then
                pot.anim, pot.anim_loaded = 0, 0xFF
            end
            h.end_navi(me)
            return
        end
    elseif s.mode == 5 then
        -- GateMan V1..V3 (`Act4C` `0x080A1878..0x080A18FE`):
        --   sub_phase 0: spawn `3 / 4 / 5` `"10-55"` soldiers (`20`f apart) -> wait `30`f
        --   sub_phase 1: close chest `anim 7` (8f) -> wait `30`f
        --   sub_phase 2: leave
        if s.sub_phase == 0 then
            s.step_n += 1
            local sol = battle.spawn(GATEMAN_SOLDIER_KIND)
            if sol then
                sol.panel_x, sol.panel_y = me.panel_x, me.panel_y
                sol.alliance, sol.flip = side, me.flip
                sol.element = 0
                sol.run_while_dimmed = true
                sol:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
            end
            if s.step_n >= s.max_steps then
                s.sub_phase = 1
                me.timer = 30
            else
                me.timer = 20
            end
        elseif s.sub_phase == 1 then
            me.anim, me.anim_loaded = 7, 0xFF
            s.sub_phase = 2
            me.timer = 30
        else
            h.end_navi(me)
            return
        end
    elseif s.mode == 6 then
        -- GateSP (`Act4D` `0x080A1AD4`):
        --   sub_phase 0: spawn `"10-57"` `anim 0` barrel (40f, `flip = alliance ^ 1`), wait 30f
        --   sub_phase 1: fire `"10-57"` `anim 1` cannonball (`6`f/panel over holes), wait 10f
        --   sub_phase 2: close chest `anim 7` (8f), wait 20f -> leave
        if s.sub_phase == 0 then
            h.dim_effect(me.pos, GATESP_BARREL_FX, bit32.bxor(side, 1))
            s.sub_phase = 1
            me.timer = 30
        elseif s.sub_phase == 1 then
            s.a1 = 0
            local sx = me.panel_x + dir
            if field.valid(sx, me.panel_y) then
                local ball = battle.spawn(GATESP_BALL_KIND)
                if ball and ball.active then
                    ball.related1 = me
                    ball.panel_x, ball.panel_y = sx, me.panel_y
                    ball.alliance, ball.flip = side, me.flip
                    ball.element = 0
                    ball.run_while_dimmed = true
                    ball:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                    s.active_snakes = 1
                end
            end
            s.sub_phase = 2
            me.timer = 1
        elseif s.sub_phase == 2 then
            s.a1 += 1
            if s.active_snakes > 0 and s.a1 < 120 then
                me.timer = 1
            else
                s.sub_phase = 3
                me.timer = 20
            end
        elseif s.sub_phase == 3 then
            me.anim, me.anim_loaded = 7, 0xFF
            s.sub_phase = 4
            me.timer = 8
        elseif s.sub_phase == 4 then
            me.anim, me.anim_loaded = 0, 0xFF
            s.sub_phase = 5
            me.timer = 12
        else
            h.end_navi(me)
            return
        end
    elseif s.mode == 7 then
        -- PlanetMan: SFX `0x98` at `16`f -> `4`f finish lock-on -> 4 planets + `120`f (`0x78`) hold!
        if s.sub_phase == 0 then
            s.sub_phase = 1
            battle.play_sound(SFX.planet_lock)
            me.timer = 4
        elseif s.sub_phase == 1 then
            s.sub_phase = 2
            local tx, ty = s.a1, s.a2
            local offs = { { 0, -1 }, { 1, 0 }, { 0, 1 }, { -1, 0 } }
            for i, off in offs do
                local px, py = tx + off[1], ty + off[2]
                if h.panel_free_for_navi(me, px, py, true) then
                    local orb = battle.spawn(PLANET_ORB_KIND)
                    if orb then
                        orb.panel_x, orb.panel_y = px, py
                        orb.alliance, orb.flip = side, me.flip
                        orb.element = 4 -- Wood for ALL 4 planets!
                        orb.run_while_dimmed = true
                        orb:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                        local os = orb.state :: PlanetOrbState
                        os.sub = i - 1
                        os.tx, os.ty = tx, ty
                    end
                end
            end
            me.timer = 120
        else
            h.end_navi(me)
            return
        end
    elseif s.mode == 8 then
        -- NapalmMan (`Act54` `0x080A35A2`): up to 5 arcing `Heat` shells (`10`f apart, `anim 8` recoil) -> wait landing -> `anim 0` `30`f hold!
        if s.sub_phase == 0 then
            s.step_n += 1
            if s.step_n <= s.max_steps then
                me.anim, me.anim_loaded = 8, 0xFF
                local pk = if s.step_n == 1
                    then s.a1
                    elseif s.step_n == 2 then s.a2
                    elseif s.step_n == 3 then s.a3
                    elseif s.step_n == 4 then s.a4
                    else s.a5
                local tx, ty = math.floor(pk / 16), pk % 16
                local sh = battle.spawn(NAPALM_SHELL_KIND)
                if sh and sh.active then
                    sh.related1 = me
                    sh.panel_x, sh.panel_y = me.panel_x, me.panel_y
                    sh.alliance, sh.flip = side, me.flip
                    sh.element = 1 -- Fire
                    sh.run_while_dimmed = true
                    sh:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                    local ss = sh.state :: NapalmShellState
                    ss.tx, ss.ty = tx, ty
                    s.active_snakes += 1
                end
                if s.step_n >= s.max_steps then
                    s.sub_phase = 1
                    s.a1 = 0
                    me.timer = 1
                else
                    me.timer = 10
                end
            else
                s.sub_phase = 1
                s.a1 = 0
                me.timer = 1
            end
        elseif s.sub_phase == 1 then
            s.a1 += 1
            if s.active_snakes > 0 and s.a1 < 120 then
                me.timer = 1
            else
                s.sub_phase = 2
                me.anim, me.anim_loaded = 0, 0xFF
                me.timer = 30
            end
        else
            h.end_navi(me)
            return
        end
    elseif s.mode == 9 then
        -- PharaohMan: 3-outcome coffin (`91`f open -> outcome -> `30`f close -> warp-out)!
        if s.a3 == 1 then
            h.end_navi(me)
            return
        end
        local cx, cy = s.a1, s.a2
        s.step_n += 1
        if s.sub_phase == 1 then
            if s.step_n == 1 then
                local lsr = battle.spawn(PHARAOH_LASER_KIND)
                if lsr then
                    lsr.panel_x, lsr.panel_y = cx, cy
                    lsr.alliance, lsr.flip = side, me.flip
                    lsr.element = 0
                    lsr.run_while_dimmed = true
                    lsr:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                end
                me.timer = 59
            else
                local cf = me.related2
                if cf and cf.active then
                    (cf.state :: PharaohCoffinState).close_now = true
                end
                s.a3 = 1
                me.timer = 30
            end
        elseif s.sub_phase == 2 then
            if s.step_n <= 2 then
                local rx = cx + dir
                if field.valid(rx, cy) and field.solid(rx, cy) then
                    local rat = battle.spawn(MUMMY_RATTON_KIND)
                    if rat then
                        rat.panel_x, rat.panel_y = rx, cy
                        rat.alliance, rat.flip = side, me.flip
                        rat.element = 0
                        rat.run_while_dimmed = true
                        rat:set_damage_word(int.u32(100 + me.stamina * 0x10000))
                    end
                end
                me.timer = 20
            else
                local cf = me.related2
                if cf and cf.active then
                    (cf.state :: PharaohCoffinState).close_now = true
                end
                s.a3 = 1
                me.timer = 30
            end
        else
            if s.step_n == 1 then
                local sx = cx + dir
                if h.panel_free_for_navi(me, sx, cy, true) then
                    local cb = battle.spawn(PHARAOH_CUBE_KIND)
                    if cb then
                        cb.panel_x, cb.panel_y = sx, cy
                        cb.alliance = side
                        cb.run_while_dimmed = true
                        obstacle.register(cb, side, 0)
                    end
                end
                me.timer = 20
            else
                local cf = me.related2
                if cf and cf.active then
                    (cf.state :: PharaohCoffinState).close_now = true
                end
                s.a3 = 1
                me.timer = 30
            end
        end
    else
        -- Bass (`Act3F` `0x0809DABC..0x0809DBBC`): `anim 5` -> `60`f charge (`SFX 0x8F` @ 0, 34) -> `15`f windup (`anim 7`) -> `8`f delay -> `20` waves (`anim 8`) -> `30`f hold!
        if s.sub_phase == 0 then
            local chg = battle.spawn(BASS_CHARGE_KIND)
            if chg then
                chg.related1 = me
                chg.panel_x, chg.panel_y = me.panel_x, me.panel_y
                chg.alliance = side
                chg.run_while_dimmed = true
            end
            battle.play_sound(SFX.barrier)
            s.sub_phase = 1
            me.timer = 34
        elseif s.sub_phase == 1 then
            battle.play_sound(SFX.barrier)
            s.sub_phase = 2
            me.timer = 26
        elseif s.sub_phase == 2 then
            s.sub_phase = 3
            me.anim, me.anim_loaded = 7, 0xFF
            me.timer = 15
        elseif s.sub_phase == 3 then
            s.sub_phase = 4
            me.anim, me.anim_loaded = 8, 0xFF
            me.timer = 8
        elseif s.sub_phase == 4 then
            s.step_n += 1
            battle.play_sound(SFX.bass_shot)
            battle.shake_camera(1, 10)
            local sx = me.panel_x + dir
            local sy = (battle.rng_positive() % 3) + 1
            if field.valid(sx, sy) then
                local wv = battle.spawn(BASS_WAVE_KIND)
                if wv then
                    wv.panel_x, wv.panel_y = sx, sy
                    wv.alliance, wv.flip = side, me.flip
                    wv.element = 0
                    wv.run_while_dimmed = true
                    wv:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                end
            end
            if s.step_n < 20 then
                me.timer = if bit32.btest(battle.rng_positive(), 2) then 12 else 8
            else
                me.anim, me.anim_loaded = 0, 0xFF
                s.sub_phase = 5
                me.timer = 30
            end
        else
            h.end_navi(me)
            return
        end
    end
    if me.visible then
        me:update_sprite_while_dimmed()
    end
end

return effects
