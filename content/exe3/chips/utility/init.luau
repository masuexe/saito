--!strict
-- EXE3 Remaining Standard Utility, Elemental, Meteor, Totem, Counter, Team & Virus Chips (52 chips):
-- GrabBack, GrabRvng, NrthWind, Fanfare, Discord, Timpani, Panic,
-- RndmMetr, HoleMetr, ShotMetr, LavaCan1-3, Volcano, IceBall, LavaBall,
-- AirStrm1-3, Totem1-3, Spice1-3, CrsShld1-3, Geyser, Shake1-3, Condor,
-- Burning, FireRatn, RockArm1-3, Needler1-3, Team1, Team2,
-- Mettaur, Bunny, Spikey, Swordy, Jelly, Mushy, Momogra, KillrEye, Scuttlst.

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local crsshld_bite = require("../objects/crsshld_bite")
local dimming_chips = require("@exelib/dimming")
local element = require("@exelib/element")
local hitbox = require("../lib/hitbox")
local math_tbl = require("../rules/math")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")
local viruses = require("@self/viruses")

local HIT_SPARKS = asset.sprite("hit-sparks")
local FIRE_FX = new.effect { sprite = HIT_SPARKS, anim = 2, palette = 0, steps = 16 }
local HEAT_BLAST_FX = new.effect { sprite = asset.sprite("heat-blast"), anim = 0, palette = 0, steps = 24 }
local SPICE_FX = new.effect { sprite = asset.sprite("spice-powder"), anim = 0, palette = 0, steps = 15 }
local BUBBLE_SPLASH_FX = new.effect { sprite = asset.sprite("bubble-splash"), anim = 0, palette = 0, steps = 26 }
local GROUND_CRACK_FX = new.effect { sprite = asset.sprite("ground-crack"), anim = 0, palette = 0, steps = 22 }
local HEAL_FX = new.effect { sprite = asset.sprite("heal"), anim = 0, palette = 0, steps = 16 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 12 }

local APPEAR_SOUND = asset.sound("appear")
local ARRIVE_SOUND = asset.sound("arrive")
local BLAST_SOUND = asset.sound("hit-bomb")
local SPREADER_SOUND = asset.sound("spreader")
local FLAMETHROWER_SOUND = asset.sound("flamethrower")
local WIND_SOUND = asset.sound("nrthwind")
local FANFARE_SOUND = asset.sound("fanfare")
local DISCORD_SOUND = asset.sound("discord")
local TIMPANI_SOUND = asset.sound("timpani")
local METEOR_FALL_SOUND = asset.sound("meteor-fall")
local THROW_SOUND = asset.sound("minibomb-throw")
local FREEZE_SOUND = asset.sound("freeze")
local RECOVER_SOUND = asset.sound("sfx-recover")
local SHIELD_SOUND = asset.sound("shield")
local GUARD_SOUND = asset.sound("guard")
local GRAB_COUNT_SOUND = asset.sound("program-advance-part") -- A6BE 0xE3
local GRAB_FALL_SOUND = asset.sound("grab-shot-fall") -- A6BE 0x78
local GRAB_LAND_SOUND = asset.sound("grab-shot-land") -- A6BE 0x79
local FLASHMAN_SOUND = asset.sound("flashman-flash") -- A6BE 0xC5
local LAVACAN_CHARGE_SOUND = asset.sound("lavacan-charge") -- A6BE 0x115
local LAVACAN_BOOST_SOUND = asset.sound("lavacan-boost") -- A6BE 0x116
local ICEBALL_LAND_SOUND = asset.sound("iceball-land") -- A6BE 0x124
local LAVABALL_LAND_SOUND = asset.sound("lavaball-land") -- A6BE 0x114
local SPICE_BLOOM_SOUND = asset.sound("spice-bloom") -- A6BE 0x10D
local GEYSER_ERUPT_SOUND = asset.sound("checkmate") -- A6BE 0xB2
local DASH_SOUND = asset.sound("dash") -- A6BE 0xB4
local BURST_SOUND = asset.sound("burst") -- A6BE 0x94
local FLAME_SOUND = asset.sound("damage") -- A6BE 0x80
local ZAPRING_SOUND = asset.sound("zapring") -- A6BE 0xB0
local SNAKE_SOUND = asset.sound("snake") -- A6BE 0xD2
local CRACK_SHOT_SOUND = asset.sound("crack-shot") -- A6BE 0x7E
local SHOCKWAVE_SOUND = asset.sound("shockwave") -- A6BE 0x7A
local TWISTER_SOUND = asset.sound("twister") -- A6BE 0xC9
local HEAT_BLAST_SOUND = asset.sound("heat-blast") -- A6BE 0xA9

local INSTRUMENT_SPRITE = asset.sprite("instrument")
local METEOR_ROCK_SPRITE = asset.sprite("meteor-rock")
local METEOR_SPRITE = asset.sprite("meteor")
local TOTEM_SPRITE = asset.sprite("totem-obj")
local FLAME_SPRITE = asset.sprite("flame")
local NEEDLER_SPRITE = asset.sprite("needler")
local NEEDLER_DART_SPRITE = asset.sprite("needler-dart")
local TEAM_SPRITE = asset.sprite("team-ally")
local TEAM_TRAP_SPRITE = asset.sprite("team-trap")
local GRAB_SHOT_SPRITE = asset.sprite("grab-shot")
local LAVACAN_SPRITE = asset.sprite("lavacan")
local CANNBALL_SPRITE = asset.sprite("cannball")
local AIR_GUST_SPRITE = asset.sprite("air-gust")
local TORNADO_SPRITE = asset.sprite("tornado")
local SHIELD_SPRITE = asset.sprite("reflector-shield")
local YOYO_SPRITE = asset.sprite("yoyo")
local GEYSER_SPRITE = asset.sprite("geyser-obj")
local SHAKE_MOLE_SPRITE = asset.sprite("shake-mole")
local PRISM_THROW_SPRITE = asset.sprite("prism-throw")
local WAVE_ARM_SPRITE = asset.sprite("wave")
local CONDOR_LOOK = attachment.look { sprite = asset.sprite("boomer"), palette = 1 } -- A6BE 0c-1e pal 1
local FIRE_PILLAR_SPRITE = asset.sprite("fire-pillar")
local RATTON_SPRITE = asset.sprite("ratton")
local ROCKARM_SPRITE = asset.sprite("rockarm-obj")
local SHOCKWAVE_SPRITE = asset.sprite("shockwave")
local GRAB_MARK_FX = new.effect { sprite = GRAB_SHOT_SPRITE, anim = 1, palette = 0, steps = 20 }
local METEOR_BURST_FX = new.effect { sprite = asset.sprite("burst"), anim = 0, palette = 0, steps = 19 }
local CRSSHLD_FADE_FX = new.effect { sprite = SHIELD_SPRITE, anim = 7, palette = 0, steps = 7 }

local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x0F880080
local TOTEM_OCCUPIED = 0x3F880080

local WIND_ELEM = element.byte("null", { "wind" })
local BREAK_ELEM = element.byte("null", { "break" })

local function dim_hitbox(owner: Object, spec: HitboxSpec)
    hitbox.dim(owner, spec)
end

local function enemy_pos(side: number): (number, number)
    local opp = battle.player(bit32.bxor(side, 1))
    if opp and not opp:status("dead") then
        return opp.panel_x, opp.panel_y
    end
    return if side == 0 then 5 else 2, 2
end

type ActTimer = { timer: number }

-- =============================================================================
-- 1. GrabBack (0x088) & GrabRvng (0x089): A6BE Dim 0x15 (`0x080F9DD0`) -> Atk 0x3C (`0x080DD450`).
--    Does **NOT** reclaim stolen panels! Counts stolen home panels (marking each with `0c-0e` anim 1
--    + SFX `0xE3`), then drops `stolen` sequential falling `0c-0e` strikes (z=256 at 8 px/t, 30t apart,
--    40/80 dmg each, `hit_mod = 3`, `sparks.heavy`, `0c-0e` anim 1 splash) onto every opponent actor!
-- =============================================================================
type GrabDropState = { stage: number, splash_ticks: number }

local GRAB_DROP_KIND = new.kind {
    id = "utility/grab-drop",
    pool = "attack",
    state = { stage = "u8", splash_ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(GRAB_SHOT_SPRITE)
            -- ROM 0x080DD484: `0c-0e` part 0 is top-left quadrant (`shadow = "with_sprite"`, no hflip).
            sprite.shadow = "with_sprite"
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0x0100_0000)
            local s = me.state :: GrabDropState
            s.stage = 0
            s.splash_ticks = 0
            battle.play_sound(GRAB_FALL_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GrabDropState
            if s.stage == 0 then
                local p = me.pos
                local nz = int.i32(p.z - 0x08_0000)
                if nz <= 0 then
                    me.pos = Vec3.new(p.x, p.y, 0)
                    battle.play_sound(GRAB_LAND_SOUND)
                    dim_hitbox(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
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
                    me.anim, me.anim_loaded = 1, 0xFF
                    s.stage = 1
                    s.splash_ticks = 20
                else
                    me.pos = Vec3.new(p.x, p.y, nz)
                end
            else
                s.splash_ticks -= 1
                if s.splash_ticks <= 0 then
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

type GrabRevState = { stolen: number, dropped: number, wait: number }

local GRAB_REVENGE_CTRL = new.kind {
    id = "utility/grab-revenge-controller",
    pool = "effect",
    state = { stolen = "u8", dropped = "u8", wait = "u8" },
    update = dimming_chips.phases {
        name = "GrabRvng",
        effect = function(me: Object)
            local s = me.state :: GrabRevState
            if me.phase_init == 0 then
                local stolen = 0
                for py = 1, 3 do
                    for px = 1, 6 do
                        local p = field.panel(px, py)
                        if p and p.home == me.alliance and p.alliance ~= me.alliance then
                            stolen += 1
                            local cx, cy = field.center(px, py)
                            local fx = battle.effect(Vec3.new(cx, cy, 0), GRAB_MARK_FX)
                            if fx then
                                fx.run_while_dimmed = true
                            end
                        end
                    end
                end
                s.stolen = stolen
                s.dropped = 0
                s.wait = 30
                if stolen > 0 then
                    battle.play_sound(GRAB_COUNT_SOUND)
                    me.phase_init = 4
                else
                    me.phase_init = 8
                end
                return
            end
            if me.phase_init == 4 then
                s.wait -= 1
                if s.wait > 0 then
                    return
                end
                local opp_side = bit32.bxor(me.alliance, 1)
                local spawned_any = false
                for _, opp in battle.alive_actors(opp_side) do
                    if not opp:status("dead") then
                        spawned_any = true
                        local d = battle.spawn(GRAB_DROP_KIND)
                        if d then
                            d.panel_x, d.panel_y = opp.panel_x, opp.panel_y
                            d.alliance, d.flip = me.alliance, me.flip
                            d.run_while_dimmed = true
                            d:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        end
                    end
                end
                s.dropped += 1
                if not spawned_any or s.dropped >= s.stolen then
                    -- Wait for final 32t drop + 20t splash (52t) before ending dim.
                    s.wait = if spawned_any then 52 else 30
                    me.phase_init = 8
                else
                    s.wait = 30
                end
                return
            end
            s.wait -= 1
            if s.wait <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

-- =============================================================================
-- 2. NrthWind (0x0B1): Dimming 0x0F (`0x080F974C`) -> AtkObj 0x2C (`0x080DB404`) + EffObj 0x10 (`0x080EEF14`).
--    Blows diagonal `10-0f` wind streaks every 8t for 100t (`SFX 0xEF`), strips ALL barriers & auras
--    from both sides (`collision.wind_strip` vs `hits_both_sides`), then waits 30t before undimming!
-- =============================================================================
type WindStreakState = { ticks: number }

local NRTHWIND_STREAK_KIND = new.kind {
    id = "utility/nrthwind-streak",
    pool = "effect",
    state = { ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(AIR_GUST_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            ;(me.state :: WindStreakState).ticks = 30
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: WindStreakState
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x10_0000), p.y, int.i32(p.z - 0x06_8000))
            s.ticks -= 1
            if s.ticks <= 0 then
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

local NRTHWIND_CTRL = new.kind {
    id = "utility/nrthwind-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "NrthWind",
        effect = function(me: Object)
            if me.phase_init == 0 then
                battle.play_sound(WIND_SOUND)
                me.timer = 100
                me.phase_init = 4
            end
            if me.phase_init == 4 then
                if me.timer % 8 == 4 then
                    local rng = battle.rng_positive()
                    local x_px = if me.alliance == 0 then (bit32.band(rng, 0x1F) - 152) else (152 - bit32.band(rng, 0x1F))
                    local y_px = bit32.band(bit32.rshift(rng, 16), 0x7F) - 64
                    local st = battle.spawn(NRTHWIND_STREAK_KIND, Vec3.px(x_px, y_px, 40))
                    if st then
                        st.alliance, st.flip = me.alliance, me.flip
                        st.run_while_dimmed = true
                    end
                end
                me.timer -= 1
                if me.timer <= 0 then
                    dim_hitbox(me, {
                        panel_x = 3,
                        panel_y = 2,
                        element = WIND_ELEM,
                        z = 0,
                        region = regions.field,
                        hit_effect = nil,
                        target = collision.hits_both_sides,
                        self_type = collision.wind_strip,
                        damage = 0,
                        hit_mod = 0,
                    })
                    for side = 0, 1 do
                        for _, actor in battle.alive_actors(side) do
                            if actor.has_collision and actor.collision.barrier == "up" then
                                actor.collision.barrier = "popped"
                                actor.collision.barrier_hp = 0
                            end
                        end
                    end
                    me.timer = 30
                    me.phase_init = 8
                end
                return
            end
            me.timer -= 1
            if me.timer <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

-- =============================================================================
-- 3. Instruments: Fanfare (0x0AA), Discord (0x0AB), Timpani (0x0AC).
--    ROM Dimming 0x26 (`0x080FB168`) -> AtkObj 0x58 (`0x080E0F5C`), table `0x080AE900`:
--      - Dimming: `14-09` anim 1 + SFX `0x92` (`appear`) at `(x+dir, y)`, 2t wait,
--        spawns 40-HP `04-1f` obstacle (`run_while_dimmed`, class 1, `own_body`, 6000t life)
--        or `14-09` anim 0 if invalid/hole/occupied, then 30t wait before undim.
--      - Obstacle cycle (paused while dimmed):
--        `Rest` (30t, `anim 3` bounce) -> `Play` (170t, `anim 4` blowing loop, tune every 64t,
--        effect every `1`/`3`/`35`t) -> `Pause` (`80`/`120`/`120`t, `anim 0`) -> `Rest`.
--      - Effects (`0x080C1830`, zero field/heal particle spam):
--        1. Fanfare (`0x080C1876`): every 1t sets 2t `invulnerable` on all same-side actors (green glow shader).
--        2. Discord (`0x080C1882`): every 3t hits `regions.field` (`elem=5`, `guard_breaking`, `confuse_4`).
--        3. Timpani (`0x080C18A0`): every 35t hits `regions.solid` (`elem=5`, `guard_breaking`, `immobilize_60`) + `shake(2, 30)`.
-- =============================================================================
-- mode: 1 = fanfare, 2 = discord, 3 = timpani
type InstObjState = { mode: number, effect_in: number, tune_in: number }

local INST_ANIM_STAND, INST_ANIM_REST, INST_ANIM_PLAY = 0, 3, 4
local INST_REST_TICKS = 30
local INST_PLAY_TICKS = 170 -- 0x55 * 2 (+ 1 init tick = 171 = 3 * 57t exact Anim 4 loops!)
local INST_TUNE_PERIOD = 64
local INST_EFFECT_PERIOD: { number } = { 1, 3, 35 }
local INST_PAUSE_TICKS: { number } = { 80, 120, 120 }
local INST_TUNES: { Sound } = { FANFARE_SOUND, DISCORD_SOUND, TIMPANI_SOUND }

local INST_WARP_IN_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 1, palette = 0, steps = 4 }
local INST_WARP_OUT_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 4 }
local INST_EXPLOSION_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 }

local function inst_dim_effect(pos: Vec3, fx_spec: Effect)
    local fx = battle.effect(pos, fx_spec)
    if fx then
        fx.run_while_dimmed = true
    end
end

local function inst_run_effect(me: Object, mode: number)
    if mode == 1 then
        -- ROM 0x080C1876: 2-tick invulnerability window on every same-side combatant (green pulsing shader, no HEAL_FX).
        for _, actor in battle.alive_actors(me.alliance) do
            if not actor:status("dead") then
                actor:set_status_timer("invulnerable", 2)
                actor:set_status("invulnerable", true)
            end
        end
    elseif mode == 2 then
        -- ROM 0x080C1882: whole-field (`0x80`), element 5, guard_breaking, 4-tick Confuse (`0x23`), no spark/FX.
        battle.hitbox(me, {
            panel_x = me.panel_x,
            panel_y = me.panel_y,
            element = 5,
            z = 0,
            region = regions.field,
            hit_effect = nil,
            target = collision.hits_navis,
            self_type = collision.guard_breaking,
            damage = 0,
            stamina = 0,
            hit_mod = 0,
            status = statuses.confuse_4,
        })
    else
        -- ROM 0x080C18A0: all solid panels (`0x83`), element 5, guard_breaking, 60-tick Immobilize (`0x41`) + shake(2, 30).
        battle.hitbox(me, {
            panel_x = me.panel_x,
            panel_y = me.panel_y,
            element = 5,
            z = 0,
            region = regions.solid,
            hit_effect = nil,
            target = collision.hits_navis,
            self_type = collision.guard_breaking,
            damage = 0,
            stamina = 0,
            hit_mod = 0,
            status = statuses.immobilize_60,
        })
        battle.shake_camera(2, 30)
    end
end

local function inst_destroy(me: Object)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    -- ROM 0x080E1194: always explodes with `0x76` (`hit-bomb`) + `14-00` explosion (27t) at `me.pos`.
    battle.play_sound(BLAST_SOUND)
    battle.effect(me.pos, INST_EXPLOSION_FX)
    me.visible = false
    me:set_lifecycle("destroy")
end

local INSTRUMENT_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        -- ROM 0x080E1058 (`Appear`): stand in anim 0, immediately transition to `Rest` (held while dimmed).
        me.anim = INST_ANIM_STAND
        me.timer2 = 10
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = inst_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.slide,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        -- ROM 0x080E1070 (`Rest`): 30 ticks in `anim 3` bounce; paused while dimmed.
        if battle.dimmed() then
            return
        end
        if me.phase == 0 then
            me.anim = INST_ANIM_REST
            me.timer2 = INST_REST_TICKS
            me.phase, me.phase_init = 4, 0
            return
        end
        local t = me.timer2 - 1
        me.timer2 = t
        if t <= 0 then
            me:set_action(obstacle.action_byte(me, 9))
        end
    end,
    [9] = function(me: Object)
        -- ROM 0x080E10B8 (`Play`): 170t in `anim 4` blowing loop -> loop-end sync -> 80/120/120t `anim 0` pause -> `Rest`.
        if battle.dimmed() then
            return
        end
        local s = me.state :: InstObjState
        local p = me.phase
        if p == 0 then
            me.anim = INST_ANIM_PLAY
            me.timer2 = INST_PLAY_TICKS
            s.effect_in = 1
            s.tune_in = 1
            me.phase, me.phase_init = 4, 0
        elseif p == 4 then
            if battle.over() then
                me.phase, me.phase_init = 8, 0
                return
            end
            s.tune_in -= 1
            if s.tune_in <= 0 then
                s.tune_in = INST_TUNE_PERIOD
                battle.play_sound(INST_TUNES[s.mode] or FANFARE_SOUND)
            end
            s.effect_in -= 1
            if s.effect_in <= 0 then
                s.effect_in = INST_EFFECT_PERIOD[s.mode] or 3
                inst_run_effect(me, s.mode)
            end
            local t = me.timer2 - 1
            me.timer2 = t
            if t <= 0 then
                me.phase, me.phase_init = 8, 0
            end
        elseif p == 8 then
            -- ROM 0x080E1150: if `battle.over()` cut playing short (`timer2 > 0`), finish the current 57t `Anim 4` loop.
            if me.timer2 > 0 and (me.timer2 % 57) ~= 0 then
                me.timer2 -= 1
                return
            end
            me.anim = INST_ANIM_STAND
            me.timer2 = INST_PAUSE_TICKS[s.mode] or 120
            me.phase, me.phase_init = 0xC, 0
        else
            if battle.over() then
                return
            end
            local t = me.timer2 - 1
            me.timer2 = t
            if t <= 0 then
                me:set_action(obstacle.action_byte(me, 8))
            end
        end
    end,
}

local function inst_tick(me: Object)
    me.visible = true
    me.sprite.white = false
    obstacle.take_hits(me, "keeps_damage")
    me:hit_spark()
    if not field.solid(me.panel_x, me.panel_y) then
        me.hp = 0
    end
    obstacle.tick_lifetime(me)
    local a = obstacle.react(me, "destroys")
    if a then
        local fn = INSTRUMENT_ACTIONS[a]
        if fn then
            fn(me)
        end
    end
    me:update_sprite()
    if me.has_collision then
        me.collision:present()
    end
end

local INSTRUMENT_KIND = new.kind {
    id = "utility/instrument-obstacle",
    pool = "attack",
    state = { mode = "u8", effect_in = "u8", tune_in = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: InstObjState
            me.visible = true
            local sprite = me.sprite
            sprite:load(INSTRUMENT_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = math.max(0, s.mode - 1)
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0
            sprite:set_animation(0)
            sprite:step()
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 40, 40
            me.timer = 6000
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_body, collision.hit_by_other_side, 3)
            me.collision:set_region(regions.single)
            me.collision:present()
            me.lifecycle = "update"
            inst_tick(me)
        elseif l == "update" then
            inst_tick(me)
        else
            me:destroy()
        end
    end,
}

type InstState = { mode: number, tx: number, ty: number }

local INSTRUMENT_CTRL = new.kind {
    id = "utility/instrument-controller",
    pool = "effect",
    state = { mode = "u8", tx = "i8", ty = "i8" },
    update = dimming_chips.phases {
        name = "Music",
        effect = function(me: Object)
            local s = me.state :: InstState
            if me.phase == 0 then
                -- ROM 0x080FB1D0: warp-in ring (`14-09` anim 1) + SFX `0x92` (`appear`) at `(x + dir, y)`, wait 2t.
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local ux = if user then user.panel_x else me.panel_x
                local uy = if user then user.panel_y else me.panel_y
                local tx, ty = ux + dir, uy
                s.tx, s.ty = tx, ty
                local cx = (40 * tx - 140) * 0x10000
                local cy = (24 * ty - 20) * 0x10000
                inst_dim_effect(Vec3.new(cx, cy, 0x10_0000), INST_WARP_IN_FX)
                battle.play_sound(APPEAR_SOUND)
                me.timer = 2
                me.phase = 4
                return
            elseif me.phase == 4 then
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t > 0 then
                    return
                end
                -- ROM 0x080FB212: check panel valid, solid & unoccupied; spawn obstacle (`run_while_dimmed`) or warp-out ring!
                local tx, ty = s.tx, s.ty
                if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                    local o = battle.spawn(INSTRUMENT_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = me.alliance, 0
                        o:set_damage_word(dimming_chips.damage_plus(me, 0))
                        o.run_while_dimmed = true
                        ;(o.state :: InstObjState).mode = s.mode
                        obstacle.register(o, me.alliance, 1)
                    end
                else
                    local cx = (40 * tx - 140) * 0x10000
                    local cy = (24 * ty - 20) * 0x10000
                    inst_dim_effect(Vec3.new(cx, cy, 0x10_0000), INST_WARP_OUT_FX)
                end
                me.timer = 30
                me.phase = 8
                return
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function inst_hook(mode: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(INSTRUMENT_CTRL, user, spec, true)
        if o then
            local st = o.state :: InstState
            st.mode = mode
        end
        return o
    end
end

-- =============================================================================
-- 4. Panic (0x029): A6BE Family 0x38 (`0x080B4262`).
--    Instant 1-tick action (`lockout = 16`): ALWAYS flashes screen (`variant = 0`, 16t) + SFX `0xC5`.
--    **ONLY if user is Confused OR has Level-3 Movement NaviCust Bug (`move_bug == 0x20`)** does it
--    fire field-wide Confuse pulse (`element = 5`, `guard_breaking`, `hit_effect = nil`, `statuses.confuse`)!
-- =============================================================================
local PANIC_ACTION = new.action {
    id = "panic/action",
    update = function(me: Object)
        if me:status("confused") or (battle.navi(me.alliance).move_bug :: number?) == 0x20 then
            battle.hitbox(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 5,
                z = 0,
                region = regions.field,
                hit_effect = nil,
                target = collision.hits_navis,
                self_type = collision.guard_breaking,
                damage = 0,
                hit_mod = 0,
                status = statuses.confuse,
            })
        end
        battle.palette_flash(0, 16, true, true)
        battle.play_sound(FLASHMAN_SOUND)
        me:exit_attack()
    end,
}

-- =============================================================================
-- 5. Meteor Rocks: RndmMetr (0x057), HoleMetr (0x058), ShotMetr (0x059).
--    ROM Dimming 0x2D (`0x080FB844`) -> AtkObj 0x30 (`0x080DB9FE`, `0c-0f`, HP 40/60/80, class 1)
--    -> AtkObj 0x0A (`0x080D6C60`, `10-0a` falling meteor):
--      - Dimming: spawns `0c-0f` rock (`run_while_dimmed`, anim 0 `13t` materialize -> anim 1 `18t` loop)
--        + SFX `0x92`, or `14-09` anim 0 warp-out if blocked, then waits 30t before undim.
--      - Meteor (`10-0a`): 30t panel-highlight warning at `(cx - facing*256px, cy, 256px)` -> SFX `0xE1`
--        -> 16t continuous diagonal fall (`vx = +facing*16px/t`, `vz = -16px/t`) -> `14-0b` burst + SFX `0x76`
--        + `shake(1, 15)` + single Fire `collision.attack` (`sparks.fire`, `hit_mod = 3`, NO panel crack!).
--      - Post-volley (`0x080DBB7C`): rock disarms and blinks for 60t before despawning!
-- =============================================================================
type MeteorFallState = { stage: number, ticks: number }

local METEOR_FALL_KIND = new.kind {
    id = "utility/meteor-fall",
    pool = "attack",
    state = { stage = "u8", ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(METEOR_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(int.i32(cx - me.facing * 0x0100_0000), cy, 0x0100_0000)
            local s = me.state :: MeteorFallState
            s.stage = 0
            s.ticks = 30
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: MeteorFallState
            field.highlight(me.panel_x, me.panel_y)
            if s.stage == 0 then
                s.ticks -= 1
                if s.ticks <= 0 then
                    battle.play_sound(METEOR_FALL_SOUND)
                    s.stage = 1
                    s.ticks = 16
                end
            else
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + me.facing * 0x10_0000), p.y, int.i32(p.z - 0x10_0000))
                s.ticks -= 1
                if s.ticks <= 0 then
                    local cx, cy = field.center(me.panel_x, me.panel_y)
                    me.pos = Vec3.new(cx, cy, 0)
                    if field.solid(me.panel_x, me.panel_y) then
                        battle.hitbox(me, {
                            panel_x = me.panel_x,
                            panel_y = me.panel_y,
                            element = 1, -- fire
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.fire,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        battle.effect(Vec3.new(cx, cy, 0), METEOR_BURST_FX)
                        battle.play_sound(BLAST_SOUND)
                        battle.shake_camera(1, 15)
                    end
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local METEOR_ROCK_HP: { number } = { 40, 60, 80 }
local METEOR_COUNT: { number } = { 12, 15, 9 }
local METEOR_INTERVAL: { number } = { 30, 20, 20 }

type MeteorRockState = {
    mode: number,
    remaining: number,
    cd: number,
    step: number,
    blink_left: number,
}

local function meteor_rock_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    if me.hp == 0 then
        battle.effect(me.pos, INST_EXPLOSION_FX)
        battle.play_sound(BLAST_SOUND)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local function pick_meteor_target(me: Object, s: MeteorRockState): (number?, number?)
    local opp_side = bit32.bxor(me.alliance, 1)
    if s.mode == 1 then
        -- ROM 0x080DBC20 (RndmMetr): 10/16 chance enemy-occupied enemy-alliance panel, else uniform enemy-alliance panel.
        if (battle.rng_positive() % 16) < 10 then
            local actors: { number } = {}
            for _, opp in battle.alive_actors(opp_side) do
                if not opp:status("dead") and field.valid(opp.panel_x, opp.panel_y) then
                    local p = field.panel(opp.panel_x, opp.panel_y)
                    if p and p.alliance == opp_side and p.kind ~= "missing" then
                        table.insert(actors, bit32.bor(opp.panel_x, bit32.lshift(opp.panel_y, 4)))
                    end
                end
            end
            if #actors == 0 then
                return nil, nil
            end
            local pick = actors[(battle.rng_positive() % #actors) + 1]
            return bit32.band(pick, 0x0F), bit32.rshift(pick, 4)
        end
        local candidates: { number } = {}
        for y = 1, 3 do
            for x = 1, 6 do
                local p = field.panel(x, y)
                if p and p.alliance == opp_side and p.kind ~= "missing" then
                    table.insert(candidates, bit32.bor(x, bit32.lshift(y, 4)))
                end
            end
        end
        if #candidates == 0 then
            return nil, nil
        end
        local pick = candidates[(battle.rng_positive() % #candidates) + 1]
        return bit32.band(pick, 0x0F), bit32.rshift(pick, 4)
    elseif s.mode == 2 then
        -- ROM 0x080DBC98 (HoleMetr): sweeps enemy-alliance panels from BACK-MOST column inward (y = 1, 2, 3)!
        local list: { number } = {}
        local start_x = if me.alliance == 0 then 6 else 1
        local end_x = if me.alliance == 0 then 1 else 6
        local step_x = if me.alliance == 0 then -1 else 1
        for x = start_x, end_x, step_x do
            for y = 1, 3 do
                local p = field.panel(x, y)
                if p and p.alliance == opp_side and p.kind ~= "missing" then
                    table.insert(list, bit32.bor(x, bit32.lshift(y, 4)))
                end
            end
        end
        if #list == 0 then
            return nil, nil
        end
        local packed = list[(s.step % #list) + 1]
        return bit32.band(packed, 0x0F), bit32.rshift(packed, 4)
    else
        -- ROM 0x080DBD22 (ShotMetr): exact mirror `tx = 2 * rock.x - user.x` (unclamped; skips if off-field or non-enemy!).
        local user = battle.player(me.alliance)
        local ux = if user and not user:status("dead") then user.panel_x else (me.panel_x - me.facing)
        local tx = 2 * me.panel_x - ux
        local ty = (s.step % 3) + 1
        if not field.valid(tx, ty) then
            return nil, nil
        end
        local p = field.panel(tx, ty)
        if not p or p.alliance ~= opp_side or p.kind == "missing" then
            return nil, nil
        end
        return tx, ty
    end
end

local METEOR_ROCK_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        -- ROM 0x080DBA98: play 13t `anim 0` materialize (`run_while_dimmed`), then switch to `anim 1` when un-dimmed!
        if me.sprite.steps < 13 or battle.dimmed() then
            return
        end
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, TOTEM_OCCUPIED) then
            me:set_action(2)
            return
        end
        local s = me.state :: MeteorRockState
        me.anim, me.anim_loaded = 1, 0xFF
        me.collision:set_region(regions.single)
        s.cd = METEOR_INTERVAL[s.mode] or 20
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = meteor_rock_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.slide,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if not field.solid(me.panel_x, me.panel_y) then
            me.hp = 0
            me:set_action(2)
            return
        end
        if battle.dimmed() then
            return
        end
        local s = me.state :: MeteorRockState
        if battle.over() or s.blink_left > 0 then
            if s.blink_left == 0 then
                s.blink_left = 60
                me.collision:set_region(nil)
            else
                s.blink_left -= 1
                if s.blink_left == 0 then
                    me:set_action(2)
                    return
                end
            end
            me.visible = bit32.btest(s.blink_left, 2)
            return
        end
        s.cd -= 1
        if s.cd > 0 then
            return
        end
        if s.remaining == 0 then
            s.blink_left = 60
            me.collision:set_region(nil)
            return
        end
        local tx, ty = pick_meteor_target(me, s)
        if tx ~= nil and ty ~= nil then
            local m = battle.spawn(METEOR_FALL_KIND)
            if m then
                m.panel_x, m.panel_y = tx, ty
                m.alliance, m.flip = me.alliance, me.flip
                m.element = 1
                m:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
            end
        end
        s.step += 1
        s.remaining -= 1
        s.cd = METEOR_INTERVAL[s.mode] or 20
    end,
}

local METEOR_ROCK_KIND = new.kind {
    id = "utility/meteor-rock",
    pool = "attack",
    state = { mode = "u8", remaining = "u8", cd = "u8", step = "u8", blink_left = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: MeteorRockState
            local hp = METEOR_ROCK_HP[s.mode] or 40
            me.visible = true
            local sprite = me.sprite
            sprite:load(METEOR_ROCK_SPRITE)
            -- ROM 0x080DBA3E: `0c-0f` part 0 is 16x8 shadow (`shadow = "ground"`), 1 palette (`palette = 0`), Null body!
            sprite.shadow = "ground"
            sprite.palette = 0
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = hp, hp
            me.timer = 6000
            s.remaining = METEOR_COUNT[s.mode] or 12
            s.cd = METEOR_INTERVAL[s.mode] or 20
            s.step = 0
            s.blink_left = 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_body, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me, "keeps_damage")
            me:hit_spark()
            obstacle.tick_lifetime(me)
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = METEOR_ROCK_ACTIONS[a]
                if fn then
                    fn(me)
                end
            end
            if battle.dimmed() then
                me:update_sprite_while_dimmed()
            else
                me:update_sprite()
            end
            if me.has_collision then
                me.collision:present()
            end
        else
            me:destroy()
        end
    end,
}

type MeteorState = { mode: number }

local METEOR_CTRL = new.kind {
    id = "utility/meteor-controller",
    pool = "effect",
    state = { mode = "u8" },
    update = dimming_chips.phases {
        name = "Meteor",
        effect = function(me: Object)
            local s = me.state :: MeteorState
            if me.phase_init == 0 then
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local ux = if user then user.panel_x else me.panel_x
                local uy = if user then user.panel_y else me.panel_y
                local tx, ty = ux + dir, uy
                if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, TOTEM_OCCUPIED) then
                    local o = battle.spawn(METEOR_ROCK_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = me.alliance, 0
                        o.element = 0
                        o.run_while_dimmed = true
                        o:set_damage_word(dimming_chips.damage_plus(me, 0))
                        ;(o.state :: MeteorRockState).mode = s.mode
                        obstacle.register(o, me.alliance, 1)
                    end
                    battle.play_sound(APPEAR_SOUND)
                else
                    local cx = (40 * tx - 140) * 0x10000
                    local cy = (24 * ty - 20) * 0x10000
                    inst_dim_effect(Vec3.new(cx, cy, 0x10_0000), INST_WARP_OUT_FX)
                end
                me.timer = 30
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function meteor_hook(mode: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(METEOR_CTRL, user, spec, true)
        if o then
            local st = o.state :: MeteorState
            st.mode = mode
        end
        return o
    end
end

-- =============================================================================
-- 6. LavaCan1-3 (0x007..0x009), Volcano (0x072), IceBall (0x019), LavaBall (0x01A)
--    - LavaCan1-3 & Volcano (Fam 0x34 `0x080B3FAC` -> Atk 0x01 `0x080D5E28`, `lockout = 10`):
--      30t windup (`0x36` + `0c-33` anim 0, SFX `0x115`) -> `0x3D` (`14t`) + `0c-33` anim 1;
--      reverts own-side `"lava"` panels to `"normal"` (+10 dmg each); on hit bursts `0c-15` (`SFX 0xA9`)
--      across `regions.fork` (`absorbed == 0`) or `regions.wide` + `piercing` (`absorbed > 0`)!
--    - IceBall / LavaBall (Fam 0x07 sub 5/6 -> Atk #5 `10-2d` pal 1/2): ballistic throw
--      to `(x+3*dir, y)`; IceBall sets `"ice"` (NO direct freeze status!, SFX `0x124`),
--      LavaBall sets `"lava"` (SFX `0x114`)!
-- =============================================================================
local LAVACAN_LOOKS = {
    attachment.look { sprite = LAVACAN_SPRITE, palette = 0 },
    attachment.look { sprite = LAVACAN_SPRITE, palette = 1 },
    attachment.look { sprite = LAVACAN_SPRITE, palette = 2 },
    attachment.look { sprite = LAVACAN_SPRITE, palette = 3 },
}

type LavaShotState = { boosted: boolean }

local LAVACAN_SHOT_KIND = new.kind {
    id = "utility/lavacan-shot",
    pool = "attack",
    state = { boosted = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: LavaShotState
            me.visible = false
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            -- Probe panel-by-panel (`collision.nothing` vs `hits_navis`), bursting `fork` or `wide` on contact!
            local _ = s
            me:setup_collision(collision.nothing, collision.hits_navis, 0)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: LavaShotState
            if c.hit_flags ~= 0 then
                c:set_region(nil)
                local burst_reg = if s.boosted then regions.wide else regions.fork
                local self_type = if s.boosted then collision.piercing else collision.attack
                hitbox.spawn(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 1, -- fire
                    z = 0x18_0000,
                    region = burst_reg,
                    hit_effect = sparks.fire,
                    target = collision.hits_navis,
                    self_type = self_type,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(me.panel_x, me.panel_y, burst_reg, me.alliance, HEAT_BLAST_FX, 0x10_0000)
                battle.play_sound(HEAT_BLAST_SOUND)
                me:set_lifecycle("destroy")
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
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
        else
            me:destroy()
        end
    end,
}

type LavaCanActState = { timer: number, absorbed: number }

local function make_lavacan_action(id: string, pal_idx: number, three_rows: boolean): Action
    return new.action {
        id = id,
        state = { timer = "u16", absorbed = "u8" },
        update = function(me: Object, s: LavaCanActState)
            if me.step_init == 0 then
                me:set_animation(anims.FLAMETHROWER)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, LAVACAN_LOOKS[pal_idx] or LAVACAN_LOOKS[1], "related", 0)
                s.timer = 0
                s.absorbed = 0
                -- ROM 0x0800BF5A: count & consume all `"lava"` panels on user's own side!
                for py = 1, 3 do
                    for px = 1, 6 do
                        local p = field.panel(px, py)
                        if p and p.alliance == me.alliance and p.kind == "lava" then
                            s.absorbed += 1
                            field.set_type(px, py, "normal")
                            local cx, cy = field.center(px, py)
                            battle.effect(Vec3.new(cx, cy, 0x08_0000), FIRE_FX)
                        end
                    end
                end
                battle.play_sound(LAVACAN_CHARGE_SOUND)
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 30 then
                -- ROM 0x080B404E: switch MegaMan to `0x3D` (`LAVACAN_FIRE`, 14t) and attachment `0c-33` to `anim 1`!
                me:set_animation(anims.LAVACAN_FIRE)
                if me.related1 then
                    me.related1.anim, me.related1.anim_loaded = 1, 0xFF
                end
            elseif s.timer == 32 then
                local base_dmg = me.attack_damage + me.extra + s.absorbed * 10
                local dmg_word = int.u32(base_dmg + me.hit_param * 0x10000)
                local boosted = s.absorbed > 0
                battle.play_sound(if boosted then LAVACAN_BOOST_SOUND else SPREADER_SOUND)
                local sx = me.panel_x + me.facing
                local rows = if three_rows then { me.panel_y, me.panel_y - 1, me.panel_y + 1 } else { me.panel_y }
                for _, ry in rows do
                    if field.valid(sx, ry) then
                        local shot = battle.spawn(LAVACAN_SHOT_KIND)
                        if shot then
                            shot.panel_x, shot.panel_y = sx, ry
                            shot.alliance, shot.flip = me.alliance, me.flip
                            shot.element = 1 -- fire
                            shot:set_damage_word(dmg_word)
                            ;(shot.state :: LavaShotState).boosted = boosted
                        end
                    end
                end
            elseif s.timer >= 44 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

local VOLCANO_ACTION = make_lavacan_action("volcano/action", 4, true)

type ElemBallState = {
    land_px: number,
    land_py: number,
    ticks_left: number,
    vz: number,
    is_ice: boolean,
}

local ELEM_BALL_SPEED_X = 0x02_C000
local ELEM_BALL_INIT_VZ = 0x02_72EF
local ELEM_BALL_GRAVITY = -0x2800
local ELEM_BALL_FLIGHT_TICKS = 45

local ELEM_BALL_KIND = new.kind {
    id = "utility/elem-ball",
    pool = "attack",
    state = {
        land_px = "i8",
        land_py = "i8",
        ticks_left = "u8",
        vz = "i32",
        is_ice = "bool",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: ElemBallState
            me.visible = true
            local sprite = me.sprite
            sprite:load(CANNBALL_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = if s.is_ice then 1 else 2
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks_left = ELEM_BALL_FLIGHT_TICKS
            s.vz = ELEM_BALL_INIT_VZ
            me.vel = Vec3.new(me.facing * ELEM_BALL_SPEED_X, 0, ELEM_BALL_INIT_VZ)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() or battle.dimmed() then
                if battle.over() then
                    me.visible = false
                    me:set_lifecycle("destroy")
                end
                return
            end
            local s = me.state :: ElemBallState
            s.ticks_left -= 1
            if s.ticks_left > 0 then
                local vz = int.i32(s.vz + ELEM_BALL_GRAVITY)
                s.vz = vz
                local p = me.pos
                local nz = int.i32(p.z + vz)
                if nz > 0 then
                    me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, nz)
                    me:update_sprite()
                    return
                end
            end
            local lx, ly = s.land_px, s.land_py
            local end_x = (40 * lx - 140) * 0x10000
            local end_y = (24 * ly - 20) * 0x10000
            me.pos = Vec3.new(end_x, end_y, 0)
            if field.valid(lx, ly) and field.solid(lx, ly) then
                -- ROM 0x080D6562 / 0x080D658A: IceBall does NOT directly inflict Freeze status!
                battle.hitbox(me, {
                    panel_x = lx,
                    panel_y = ly,
                    element = if s.is_ice then 2 else 1,
                    z = 0,
                    region = regions.single,
                    hit_effect = if s.is_ice then sparks.aqua else sparks.fire,
                    target = collision.hits_navis,
                    self_type = collision.thrown_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                field.set_type(lx, ly, if s.is_ice then "ice" else "lava")
                battle.play_sound(if s.is_ice then ICEBALL_LAND_SOUND else LAVABALL_LAND_SOUND)
            end
            battle.effect(Vec3.new(end_x, end_y, 0), PUFF_FX)
            me.visible = false
            me:set_lifecycle("destroy")
        else
            me:destroy()
        end
    end,
}

local function make_elem_ball_action(id: string, is_ice: boolean): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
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
                battle.play_sound(THROW_SOUND)
                local p = me.pos
                local origin = Vec3.new(int.i32(p.x - me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
                local b = battle.spawn(ELEM_BALL_KIND, origin)
                if b then
                    b.panel_x, b.panel_y = me.panel_x, me.panel_y
                    b.alliance, b.flip = me.alliance, me.flip
                    b.element = if is_ice then 2 else 1
                    b:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    local bs = b.state :: ElemBallState
                    bs.land_px = me.panel_x + me.facing * 3
                    bs.land_py = me.panel_y
                    bs.is_ice = is_ice
                end
            elseif s.timer >= 22 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 7. AirStrm1-3 (0x032..0x034): A6BE Fam 0x31 (`0x080B3CB4`, `lockout = 60`):
--    - Weapon attachment: `0c-32` (`wave`) pal 0/1/2 (`anim 0` in Phase 1, `anim 1` in Phase 2).
--    - Phase 1 (100/80/60t): SFX `0xEF` once at start; every 12t cycling rows 3,2,1 spawns `10-0f`
--      suction gust (`Atk 0x1E` `0x080D9078`) at back-most enemy panel on row, blowing BACKWARD toward
--      user (`-10 px/t`), stripping barriers (`wind_strip`), pulling enemies 1 panel forward, and turning
--      into a 50-dmg brown Sand-gust (`pal 1`) if crossing a `"sand"` panel!
--    - Phase 2 (50t): after 20t windup, spawns 3 stationary Tornadoes (`Atk 0x59` `0x080E11F8`, `0c-1a`
--      pal 1 [or pal 2 on sand], 30t life, re-arming every 10t -> up to 3 Null hits, `hit_mod = 1`, SFX `0xC9`)
--      10t apart on front-most enemy column of all 3 rows in shuffled order!
-- =============================================================================
local AIRSTRM_LOOKS = {
    attachment.look { sprite = WAVE_ARM_SPRITE, palette = 0 },
    attachment.look { sprite = WAVE_ARM_SPRITE, palette = 1 },
    attachment.look { sprite = WAVE_ARM_SPRITE, palette = 2 },
}

local function panel_has_obstacle(x: number, y: number): boolean
    for _, obj in field.all_objects() do
        if obj.active and obj.panel_x == x and obj.panel_y == y and obstacle.present(obj) then
            return true
        end
    end
    return false
end

local function airstrm_gust_start_x(side: number, ux: number, row: number): number?
    local dir = if side == 0 then 1 else -1
    local x = ux + dir
    local last_enemy_x: number? = nil
    while x >= 1 and x <= 6 do
        if panel_has_obstacle(x, row) then
            break
        end
        local p = field.panel(x, row)
        if p and p.alliance ~= side then
            last_enemy_x = x
        end
        x += dir
    end
    return last_enemy_x
end

local function airstrm_front_enemy_x(side: number, row: number): number?
    local start_x = if side == 0 then 1 else 6
    local end_x = if side == 0 then 6 else 1
    local step_x = if side == 0 then 1 else -1
    for x = start_x, end_x, step_x do
        local p = field.panel(x, row)
        if p and p.alliance ~= side and p.kind ~= "missing" then
            return x
        end
    end
    return nil
end

type AirGustState = { sandy: boolean }

local AIRSTRM_GUST_KIND = new.kind {
    id = "utility/airstrm-gust",
    pool = "attack",
    state = { sandy = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(AIR_GUST_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            ;(me.state :: AirGustState).sandy = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.wind_strip, collision.hits_navis, 0)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: AirGustState
            if c.hit_flags ~= 0 then
                if not s.sandy then
                    -- ROM 0x080B4BC8: Wind gusts pull opponent 1 panel toward user (`-me.facing`), ignoring SuperArmor!
                    local opp_side = bit32.bxor(me.alliance, 1)
                    for _, opp in battle.alive_actors(opp_side) do
                        if opp.panel_x == me.panel_x and opp.panel_y == me.panel_y and not opp:status("dead") then
                            local nx = opp.panel_x - me.facing
                            if field.valid(nx, opp.panel_y) then
                                local np = field.panel(nx, opp.panel_y)
                                if np and np.alliance == opp.alliance and field.check(nx, opp.panel_y, SOLID_PANEL, OCCUPIED_PANEL) and opp:can_move() then
                                    opp.panel_x = nx
                                    opp.future_panel_x, opp.future_panel_y = nx, opp.panel_y
                                    opp:set_coordinates_from_panel()
                                    opp:update_collision_panels()
                                end
                            end
                        end
                    end
                else
                    c:set_region(nil)
                end
            end
            -- ROM 0x080D921E: picking up a `"sand"` panel turns gust brown (`pal 1`) + 50 Null dmg!
            if not s.sandy then
                local cp = field.panel(me.panel_x, me.panel_y)
                if cp and cp.kind == "sand" then
                    s.sandy = true
                    field.set_type(me.panel_x, me.panel_y, "normal")
                    me.sprite.palette = 1
                    me.element = 0
                    me:set_damage_word(50)
                    me:setup_collision(collision.attack, collision.hits_navis, 3)
                    c:set_hit_effect(sparks.heavy)
                    c:set_region(regions.single)
                end
            end
            -- Gust blows BACKWARD toward user (`-me.facing * 10 px/tick`), stopping once leaving enemy area or hitting obstacle!
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x - me.facing * 0x0A_0000), p.y, 0)
            local nx, ny = field.panel_at(me.pos.x, me.pos.y, me.alliance)
            me.panel_x, me.panel_y = nx, ny
            if not field.valid(nx, ny) or panel_has_obstacle(nx, ny) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local np = field.panel(nx, ny)
            if not np or np.alliance == me.alliance then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = nx, ny
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type AirTornadoState = { life: number, rearm_cd: number }

local AIRSTRM_TORNADO_KIND = new.kind {
    id = "utility/airstrm-tornado",
    pool = "attack",
    state = { life = "u8", rearm_cd = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(TORNADO_SPRITE)
            sprite.shadow = "with_sprite"
            local cp = field.panel(me.panel_x, me.panel_y)
            local is_sand = cp ~= nil and cp.kind == "sand"
            if is_sand then
                field.set_type(me.panel_x, me.panel_y, "normal")
            end
            sprite.palette = if is_sand then 2 else 1
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.element = 0 -- Null (ROM 0x080E1266)
            local s = me.state :: AirTornadoState
            s.life = 30
            s.rearm_cd = 10
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 1)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(TWISTER_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or battle.dimmed() then
                if battle.over() then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                c:present()
                return
            end
            local s = me.state :: AirTornadoState
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            s.life -= 1
            if s.life <= 0 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            s.rearm_cd -= 1
            if s.rearm_cd <= 0 then
                s.rearm_cd = 10
                c:set_region(regions.single)
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type AirStrmState = { timer: number, phase: number, gust_row: number, rows: { number }, fired: number }

local function make_airstrm_action(id: string, tier: number, phase1_dur: number): Action
    return new.action {
        id = id,
        state = { timer = "u16", phase = "u8", gust_row = "u8", rows = "u8[3]", fired = "u8" },
        update = function(me: Object, s: AirStrmState)
            if me.step_init == 0 then
                me:set_animation(anims.FLAMETHROWER)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, AIRSTRM_LOOKS[tier] or AIRSTRM_LOOKS[1], "related", 0)
                battle.play_sound(WIND_SOUND)
                s.timer = 0
                s.phase = 0
                s.gust_row = 3
                s.fired = 0
                local r = { 1, 2, 3 }
                for i = 3, 2, -1 do
                    local j = (battle.rng_positive() % i) + 1
                    r[i], r[j] = r[j], r[i]
                end
                s.rows[1], s.rows[2], s.rows[3] = r[1], r[2], r[3]
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.phase == 0 then
                -- Phase 1: suction wind gusts every 12t cycling rows 3,2,1 from back-most enemy panel inward!
                if s.timer % 12 == 1 then
                    local gx = airstrm_gust_start_x(me.alliance, me.panel_x, s.gust_row)
                    if gx ~= nil then
                        local g = battle.spawn(AIRSTRM_GUST_KIND)
                        if g then
                            g.panel_x, g.panel_y = gx, s.gust_row
                            g.alliance, g.flip = me.alliance, me.flip
                            g.element = WIND_ELEM
                            g:set_damage_word(0)
                        end
                    end
                    s.gust_row = if s.gust_row <= 1 then 3 else (s.gust_row - 1)
                end
                if s.timer >= phase1_dur then
                    s.phase = 1
                    s.timer = 0
                    if me.related1 then
                        me.related1.anim, me.related1.anim_loaded = 1, 0xFF
                    end
                end
            else
                -- Phase 2 (`0x080B3D66`): 20t windup, then 3 stationary Tornadoes 10t apart on front-most enemy column!
                if s.fired < 3 and (s.timer == 20 or s.timer == 30 or s.timer == 40) then
                    s.fired += 1
                    local row = s.rows[s.fired]
                    local tx = airstrm_front_enemy_x(me.alliance, row)
                    if tx ~= nil and field.valid(tx, row) then
                        local t = battle.spawn(AIRSTRM_TORNADO_KIND)
                        if t then
                            t.panel_x, t.panel_y = tx, row
                            t.alliance, t.flip = me.alliance, me.flip
                            t.element = 0
                            t:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        end
                    end
                end
                if s.timer >= 50 then
                    me.related1 = nil
                    me:exit_attack()
                end
            end
        end,
    }
end

-- =============================================================================
-- 8. Totem1-3 (0x037..0x039): Family 0x39 (0x080B42B0) -> AtkObj 0x8C (0x080E8B5C).
--    Destructible 50-HP obstacle (`04-25` pal 0/1/2, class 1) on solid unoccupied panel ahead.
--    Cycles `tier` times (1 / 2 / 3): waits 30t -> fires row flame wave (`0c-10`, SFX 0x82) ->
--    waits 10t -> heals owner 120 HP (ROM 0x78) -> waits 100t -> next cycle or vanish.
-- =============================================================================
-- =============================================================================
-- 8. Totem1-3 (0x037..0x039): A6BE Family 57 (`0x080B42B0`) -> AtkObj `0x080E8B5C` + Flame `0x080D6FD0`:
--    - Instant non-dimming placement (`lockout = 16`, NO buster pose!): spawns `14-09` anim 1 warp-in ring
--      at `(x + facing, y, 16px)` + SFX `0x92` (`appear`) when solid & unoccupied!
--    - Obstacle: `04-25` pal 0/1/2, `shadow = "ground"`, `set_flip(alliance ^ 1)`, Wood body (`element = 4`), 50 HP.
--    - 4-anim rotation cycle (`tier` = 1/2/3 cycles):
--        * `anim 0` (or `anim 3` 11t spin-to-fire on cycle 2+) + 30t wait ->
--        * Spawns 3-panel continuous `0c-10` flame stream (`pos.x = cx - facing * 16px`, `pos.z = -20px`,
--          30t life per segment, chaining every 6t loop, `collision.attack`, `hit_mod = 3`, panel highlight,
--          SFX `0x82` at ticks 1 & 16) for 30t ->
--        * `anim 1` (8t spin from Fire face -> Heal face) + 10t wait ->
--          heals owner 120 HP (`0c-06` anim 0 on owner + SFX `0x72`) + 100t wait ->
--        * Despawns (`14-09` anim 0 warp-out ring) or spins back via `anim 3` (11t)!
-- =============================================================================
local TOTEM_WARP_IN_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 1, palette = 0, steps = 4 }
local TOTEM_WARP_OUT_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 4 }
local TOTEM_BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 }

type TotemFlameState = {
    life: number,
    arm_wait: number,
    chain_left: number,
}

local TOTEM_FLAME_KIND: Kind
TOTEM_FLAME_KIND = new.kind {
    id = "utility/totem-flame",
    pool = "attack",
    state = { life = "u8", arm_wait = "u8", chain_left = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: TotemFlameState
            me.visible = true
            local sprite = me.sprite
            sprite:load(FLAME_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0
            sprite:set_animation(0)
            sprite:step()
            me:set_coordinates_from_panel()
            -- ROM 0x080E8CB4..0x080E8CB8 + 0x080D700E..0x080D7028 (`0x080D706C` = 16px):
            -- `pos.x = cx - facing * 16px`, `pos.z = -20px` (lowers `-35px` OAM flame to Totem's mouth!).
            me.pos = Vec3.new(int.i32(me.pos.x - me.facing * 0x10_0000), me.pos.y, -0x14_0000)
            me.element = 1 -- fire
            s.life = 30
            s.arm_wait = 6
            if not me:create_collision() then
                me:free()
                return
            end
            local c = me.collision
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            c:set_region(nil)
            c:set_hit_effect(sparks.fire)
            c:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: TotemFlameState
            s.life -= 1
            if s.life <= 0 or battle.over() or battle.dimmed() then
                c:set_region(nil)
                me.visible = false
                c:present()
                me:set_lifecycle("destroy")
                return
            end
            if s.arm_wait > 0 then
                s.arm_wait -= 1
                if s.arm_wait == 0 then
                    c:set_region(regions.single)
                    if s.chain_left > 1 then
                        local nx = me.panel_x + me.facing
                        if field.valid(nx, me.panel_y) then
                            local nxt = battle.spawn(TOTEM_FLAME_KIND)
                            if nxt then
                                nxt.panel_x, nxt.panel_y = nx, me.panel_y
                                nxt.alliance, nxt.flip = me.alliance, me.flip
                                nxt.element = 1
                                nxt:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                                ;(nxt.state :: TotemFlameState).chain_left = s.chain_left - 1
                            end
                        end
                    end
                end
            end
            if c.region ~= nil then
                field.highlight(me.panel_x, me.panel_y)
            end
            me:update_sprite()
            c:present()
        else
            me:destroy()
        end
    end,
}

type TotemState = {
    tier: number,
    cycles_left: number,
    phase: number,
    wait: number,
    sfx_cd: number,
}

local function totem_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    if me.hp == 0 then
        battle.effect(Vec3.new(me.pos.x, me.pos.y, 0), TOTEM_BLAST_FX)
        battle.play_sound(BLAST_SOUND)
    else
        battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), TOTEM_WARP_OUT_FX)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local TOTEM_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, TOTEM_OCCUPIED) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
        local s = me.state :: TotemState
        s.phase = 0
        s.wait = 30
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = totem_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.slide,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        if battle.dimmed() then
            return
        end
        local s = me.state :: TotemState
        if s.phase == 0 then
            -- Wait on Fire face (`anim 0` on cycle 1 = 30t; `anim 3` 11t spin + 30t = 41t on cycle 2+!).
            s.wait -= 1
            if s.wait <= 0 then
                me.anim, me.anim_loaded = 0, 0xFF
                local fx = me.panel_x + me.facing
                if field.valid(fx, me.panel_y) then
                    local f = battle.spawn(TOTEM_FLAME_KIND)
                    if f then
                        f.panel_x, f.panel_y = fx, me.panel_y
                        f.alliance, f.flip = me.alliance, me.flip
                        f.element = 1
                        f:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        ;(f.state :: TotemFlameState).chain_left = 3
                    end
                end
                s.phase = 1
                s.wait = 30
                s.sfx_cd = 1
            end
        elseif s.phase == 1 then
            -- 30t Fire Breath (`0x080E8CD8`): SFX `0x82` every 15 ticks, then spin to Heal face (`anim 1`, 8t)!
            s.sfx_cd -= 1
            if s.sfx_cd <= 0 then
                s.sfx_cd = 15
                battle.play_sound(FLAMETHROWER_SOUND)
            end
            s.wait -= 1
            if s.wait <= 0 then
                me.anim, me.anim_loaded = 1, 0xFF
                s.phase = 2
                s.wait = 8 + 10
            end
        elseif s.phase == 2 then
            -- 8t `anim 1` spin + 10t pause (`0x080E8D28..0x080E8D74`) -> heal owner 120 HP + `0c-06` + SFX `0x72`!
            s.wait -= 1
            if s.wait == 10 then
                me.anim, me.anim_loaded = 2, 0xFF
            elseif s.wait <= 0 then
                local owner = battle.player(me.alliance)
                if owner and not owner:status("dead") then
                    owner:heal(120, true)
                    battle.effect(owner.pos, HEAL_FX)
                    battle.play_sound(RECOVER_SOUND)
                end
                s.phase = 3
                s.wait = 100
            end
        else
            -- 100t post-heal pause (`0x080E8D76..0x080E8DAC`): despawn or `anim 3` (11t) spin back to Fire face!
            s.wait -= 1
            if s.wait <= 0 then
                s.cycles_left -= 1
                if s.cycles_left == 0 then
                    me:set_action(2)
                else
                    me.anim, me.anim_loaded = 3, 0xFF
                    s.phase = 0
                    s.wait = 11 + 30
                end
            end
        end
    end,
}

local TOTEM_KIND = new.kind {
    id = "utility/totem",
    pool = "attack",
    state = { tier = "u8", cycles_left = "u8", phase = "u8", wait = "u8", sfx_cd = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: TotemState
            me.visible = true
            local sprite = me.sprite
            sprite:load(TOTEM_SPRITE)
            -- ROM 0x080E8B90: `04-25` part 0 is a 32x16 ground shadow (`shadow = "ground"`), Wood body (`0x080E8BC0`).
            sprite.shadow = "ground"
            sprite.palette = math.max(0, s.tier - 1)
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0
            sprite:set_animation(0)
            sprite:step()
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 4 -- Wood body
            me.hp, me.max_hp = 50, 50
            s.cycles_left = s.tier
            s.phase = 0
            s.wait = 30
            s.sfx_cd = 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            local fn0 = TOTEM_ACTIONS[0]
            if fn0 then
                fn0(me)
            end
            if me.has_collision then
                me.collision:present()
            end
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me)
            me:hit_spark()
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = TOTEM_ACTIONS[a]
                if fn then
                    fn(me)
                end
            end
            me:update_sprite()
            if me.has_collision then
                me.collision:present()
            end
        else
            me:destroy()
        end
    end,
}

local function make_totem_action(id: string, tier: number): Action
    return new.action {
        id = id,
        update = function(me: Object)
            -- ROM 0x080B42B0: instant spawn + `14-09` anim 1 ring + 16t chip lockout (NO buster pose!).
            local tx = me.panel_x + me.facing
            local ty = me.panel_y
            local cx = (40 * tx - 140) * 0x10000
            local cy = (24 * ty - 20) * 0x10000
            battle.effect(Vec3.new(cx, cy, 0x10_0000), TOTEM_WARP_IN_FX)
            if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, TOTEM_OCCUPIED) then
                local o = battle.spawn(TOTEM_KIND)
                if o then
                    o.panel_x, o.panel_y = tx, ty
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 4
                    local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    o:set_damage_word(damage)
                    ;(o.state :: TotemState).tier = tier
                    obstacle.register(o, me.alliance, 1)
                    battle.play_sound(APPEAR_SOUND)
                end
            end
            me:exit_attack()
        end,
    }
end

-- =============================================================================
-- 9. Spice1-3 (0x048..0x04A): A6BE Family 43 (`0x080B3972`) -> AtkObj 0x46 (`0x080DE6BC`):
--    - Instant non-dimming action (`lockout = 64`), MegaMan stays free in idle!
--    - Sweeps columns (`1..6` on Side 0, `6..1` on Side 1), skipping grassless columns in 0 ticks
--      (`0x080DE79E`), spawning `10-11` anim 0 (`SPICE_FX`, `z = 0`) + Wood `collision.attack`
--      (`hit_mod = 0`, `statuses.confuse` [480t], `hit_effect = nil`) + SFX `0x10D`, 8t between Grass columns!
-- =============================================================================
type SpiceSweepState = { col: number, wait: number }

local function spice_step_columns(me: Object, s: SpiceSweepState)
    while s.col >= 1 and s.col <= 6 do
        local hit_any = false
        for py = 3, 1, -1 do
            local p = field.panel(s.col, py)
            if p and p.kind == "grass" then
                hit_any = true
                battle.hitbox(me, {
                    panel_x = s.col,
                    panel_y = py,
                    element = 4, -- wood
                    z = 0,
                    region = regions.single,
                    hit_effect = nil,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 0,
                    status = statuses.confuse,
                })
                local cx, cy = field.center(s.col, py)
                battle.effect(Vec3.new(cx, cy, 0), SPICE_FX)
            end
        end
        s.col += me.facing
        if hit_any then
            battle.play_sound(SPICE_BLOOM_SOUND)
            if s.col < 1 or s.col > 6 then
                me:set_lifecycle("destroy")
            else
                s.wait = 8
            end
            return
        end
    end
    me:set_lifecycle("destroy")
end

local SPICE_SWEEP_KIND = new.kind {
    id = "utility/spice-sweep",
    pool = "attack",
    state = { col = "i8", wait = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: SpiceSweepState
            s.col = if me.alliance == 0 then 1 else 6
            s.wait = 0
            me:set_lifecycle("update")
            -- ROM 0x080DE6F8: executes first column scan on the spawn tick (`timer = 1 -> 0`)!
            spice_step_columns(me, s)
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: SpiceSweepState
            s.wait -= 1
            if s.wait <= 0 then
                spice_step_columns(me, s)
            end
        else
            me:destroy()
        end
    end,
}

local function make_spice_action(id: string): Action
    return new.action {
        id = id,
        update = function(me: Object)
            -- ROM 0x080B3972: spawns `AtkObj 0x46` immediately and sets `lockout = 64` (`0x40`).
            local o = battle.spawn(SPICE_SWEEP_KIND)
            if o then
                o.panel_x, o.panel_y = me.panel_x, me.panel_y
                o.alliance, o.flip = me.alliance, me.flip
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                o:set_damage_word(damage)
            end
            me:exit_attack()
        end,
    }
end

-- =============================================================================
-- 10. CrsShld1-3 (0x068..0x06A): A6BE Fam 0x05 sub 3..5 (`0x080B12D4`) -> Atk 0x44 (`0x080DE380`):
--     26-tick guard stance (`0c-03` anim 6 pal 0/1/2, SFX `0x8C`); on blocking an attack,
--     immediately cleans up shield attachment, spawns `crsshld_bite` (`Atk 0x44`), and exits;
--     on expiring naturally (`0x080B146E`), spawns `0c-03` anim 7 fade-out (`7t`) and waits 6t!
-- =============================================================================
local CRSSHLD_LOOKS = {
    attachment.look { sprite = SHIELD_SPRITE, palette = 0 },
    attachment.look { sprite = SHIELD_SPRITE, palette = 1 },
    attachment.look { sprite = SHIELD_SPRITE, palette = 2 },
}

type CrsState = { timer: number, stage: number }

local function make_crsshld_action(id: string, pal_idx: number): Action
    return new.action {
        id = id,
        state = { timer = "u16", stage = "u8" },
        update = function(me: Object, s: CrsState)
            if me.step_init == 0 then
                me:set_animation(anims.idle(me))
                me:set_status("guard", true)
                me:set_status("using_action", true)
                attachment.attach(me, CRSSHLD_LOOKS[pal_idx] or CRSSHLD_LOOKS[1], "related", 6)
                s.timer = 0
                s.stage = 0
                battle.play_sound(SHIELD_SOUND)
                me.step_init = 4
                return
            end
            if s.stage == 0 then
                if me.collision.guard_dirs ~= 0 then
                    battle.play_sound(GUARD_SOUND)
                    local dmg_word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    crsshld_bite.spawn(me, dmg_word, pal_idx - 1)
                    me.related1 = nil
                    me:set_status("guard", false)
                    s.stage = 1
                    s.timer = 1
                    return
                end
                s.timer += 1
                if s.timer >= 26 then
                    me.related1 = nil
                    me:set_status("guard", false)
                    battle.effect(me.pos, CRSSHLD_FADE_FX, me.alliance, pal_idx - 1)
                    s.stage = 1
                    s.timer = 6
                end
            else
                s.timer -= 1
                if s.timer <= 0 then
                    me:exit_attack()
                end
            end
        end,
    }
end

-- =============================================================================
-- 11. Geyser (0x06B), Shake1-3 (0x06E..0x070), Condor (0x073),
--     Burning (0x074), FireRatn (0x075), RockArm1-3 (0x091..0x093)
-- =============================================================================

-- 11a. Geyser (0x06B, A6BE `0x080B3462` -> Atk 0x2D `0x080DB78E`, `lockout = 60`):
--      Throws `0c-21` (`with_sprite`) 40t parabolic arc to `(x+3*dir, y)`.
--      **ONLY erupts if landing panel is a HOLE (non-solid!)**; fizzles in `14-02` puff on solid panel!
--      Eruption (`10-23`): `anim 0` (20t, SFX `0xB2`, center hole hit) -> `regions.neighbors` (`0x0A`)
--      Aqua splash + `anim 1` (15t) -> `regions.diagonals` (`0x0C`) Aqua splash + SFX `0xAE` + `anim 2` (20t)!
type GeyserState = {
    land_px: number,
    land_py: number,
    stage: number, -- 0=flight, 1=anim0(20t), 2=anim1(15t), 3=anim2(20t)
    tick: number,
    vz: number,
}

local GEYSER_SPEED_X = 0x02_E666
local GEYSER_INIT_VZ = 0x02_7400
local GEYSER_GRAVITY = -0x2800

local GEYSER_KIND = new.kind {
    id = "utility/geyser",
    pool = "attack",
    state = { land_px = "i8", land_py = "i8", stage = "u8", tick = "u8", vz = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: GeyserState
            me.visible = true
            local sprite = me.sprite
            sprite:load(YOYO_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            s.stage = 0
            s.tick = 40
            s.vz = GEYSER_INIT_VZ
            me.vel = Vec3.new(me.facing * GEYSER_SPEED_X, 0, GEYSER_INIT_VZ)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.aqua)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: GeyserState
            if s.stage == 0 then
                local vz = int.i32(s.vz + GEYSER_GRAVITY)
                s.vz = vz
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, math.max(0, int.i32(p.z + vz)))
                s.tick -= 1
                if s.tick <= 0 then
                    local lx, ly = s.land_px, s.land_py
                    if not field.valid(lx, ly) or field.solid(lx, ly) then
                        if field.valid(lx, ly) then
                            local ex, ey = field.center(lx, ly)
                            battle.effect(Vec3.new(ex, ey, 0), PUFF_FX)
                        else
                            battle.effect(Vec3.new(me.pos.x, me.pos.y, 0), PUFF_FX)
                        end
                        c:set_region(nil)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    local ex, ey = field.center(lx, ly)
                    me.panel_x, me.panel_y = lx, ly
                    c.panel_x, c.panel_y = lx, ly
                    me.pos = Vec3.new(ex, ey, 0)
                    local sprite = me.sprite
                    sprite:load(GEYSER_SPRITE)
                    sprite.shadow = "with_sprite"
                    me.anim, me.anim_loaded = 0, 0xFF
                    c:set_region(regions.single)
                    battle.play_sound(GEYSER_ERUPT_SOUND)
                    s.stage = 1
                    s.tick = 20
                end
            elseif s.stage == 1 then
                s.tick -= 1
                if s.tick <= 0 then
                    -- ROM 0x080DB958: orthogonal cross (`regions.neighbors` = `0x0A`) Aqua burst + `anim 1` (15t)!
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 2, -- aqua
                        z = 0,
                        region = regions.neighbors,
                        hit_effect = sparks.aqua,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.region_effects(me.panel_x, me.panel_y, regions.neighbors, me.alliance, BUBBLE_SPLASH_FX, 0)
                    me.anim, me.anim_loaded = 1, 0xFF
                    s.stage = 2
                    s.tick = 15
                end
            elseif s.stage == 2 then
                s.tick -= 1
                if s.tick <= 0 then
                    -- ROM 0x080DB98C: diagonal X (`regions.diagonals` = `0x0C`) Aqua burst + SFX `0xAE` + `anim 2` (20t)!
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 2, -- aqua
                        z = 0,
                        region = regions.diagonals,
                        hit_effect = sparks.aqua,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.region_effects(me.panel_x, me.panel_y, regions.diagonals, me.alliance, BUBBLE_SPLASH_FX, 0)
                    battle.play_sound(FREEZE_SOUND)
                    me.anim, me.anim_loaded = 2, 0xFF
                    s.stage = 3
                    s.tick = 20
                end
            else
                s.tick -= 1
                if s.tick <= 0 then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local GEYSER_ACTION = new.action {
    id = "geyser/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ActTimer)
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
            battle.play_sound(THROW_SOUND)
            local p = me.pos
            local origin = Vec3.new(int.i32(p.x - me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
            local g = battle.spawn(GEYSER_KIND, origin)
            if g then
                g.panel_x, g.panel_y = me.panel_x, me.panel_y
                g.alliance, g.flip = me.alliance, me.flip
                g.element = 2
                g:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                local gs = g.state :: GeyserState
                gs.land_px = me.panel_x + me.facing * 3
                gs.land_py = me.panel_y
            end
        elseif s.timer >= 19 then
            me:exit_attack()
        end
    end,
}

-- 11b. Shake1-3 (0x06E..0x070, A6BE `0x080B4154` -> Atk 0x84 `0x080E7924` -> Atk 0x82 `0x080E73C0`, `lockout = 30`):
--      Throws `0c-2f` prism (`40t` arc) to `(x+3*dir, y)`:
--        - If unoccupied solid panel: materializes `04-19` Shakey statue (`pal 0/1/2`, `shadow = "ground"`, class 1),
--          waits 5t (`14-09` anim 1), then sweeps continuously up & down the column in a sine wave (`60/50/40t` period)
--          for 8 panel transitions (`attack_object`, `sparks.heavy`, `hit_mod = 3`, breakable only by Breaking hits!).
--        - If hole or occupied (`0x080E7A60`): `14-02` puff + single `collision.thrown_break` fallback hit!
local SHAKE_INIT_PHASE = { 0xC0_0000, 0x00_0000, 0x40_0000 }

type ShakeDollState = {
    pal: number,
    stage: number,
    wait: number,
    sweeps_left: number,
    phase: number,
    phase_step: number,
}

local SHAKE_DOLL_KIND = new.kind {
    id = "utility/shake-mole",
    pool = "attack",
    state = {
        pal = "u8",
        stage = "u8",
        wait = "u8",
        sweeps_left = "u8",
        phase = "i32",
        phase_step = "i32",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: ShakeDollState
            me.visible = true
            local sprite = me.sprite
            sprite:load(SHAKE_MOLE_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = s.pal
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 0xFFFF, 0xFFFF
            s.stage = 0
            s.wait = 5
            s.sweeps_left = 8
            local period = math.max(40, 60 - s.pal * 10)
            s.phase = SHAKE_INIT_PHASE[me.panel_y] or 0
            s.phase_step = int.tdiv(0x0100_0000, period)
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.attack_object, collision.hit_by_other_side, 3)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x18_0000), TOTEM_WARP_IN_FX)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            -- Indestructible except by Breaking hits (`0x02`), hole under foot, or `obstacle.register` eviction (`me.hp == 0`).
            local broken_by_hit = bit32.btest(c.hit_flags, 0x02)
            if battle.over() or me.hp == 0 or broken_by_hit or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:unreserve_panel(me.future_panel_x, me.future_panel_y)
                obstacle.release_tracking(me)
                obstacle.unregister(me)
                if me.hp == 0 or broken_by_hit then
                    battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x18_0000), TOTEM_BLAST_FX)
                    battle.play_sound(BLAST_SOUND)
                else
                    battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x18_0000), TOTEM_WARP_OUT_FX)
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.hp = 0xFFFF
            if battle.dimmed() then
                c:present()
                return
            end
            -- Disarm until next panel transition if we hit an enemy body (`0x3E00_0000`) on this panel (`0x080E74B0`).
            if bit32.btest(c.hit_flags, 0x3E00_0000) then
                c:set_region(nil)
            end
            local s = me.state :: ShakeDollState
            if s.stage == 0 then
                s.wait -= 1
                if s.wait <= 0 then
                    me.anim, me.anim_loaded = 1, 0xFF
                    s.stage = 1
                end
            else
                local old_y = me.panel_y
                s.phase = int.i32(s.phase + s.phase_step)
                local idx = bit32.band(bit32.rshift(s.phase, 16), 0xFF)
                local s_val = math_tbl.sine[idx + 1] or 0
                local cx, row2_y = field.center(me.panel_x, 2)
                me.pos = Vec3.new(cx, int.i32(row2_y + int.shl(s_val * 24, 8)), 0)
                local _, ny = field.panel_at(me.pos.x, me.pos.y, me.alliance)
                ny = math.clamp(ny, 1, 3)
                me.panel_y = ny
                me.future_panel_y = ny
                c.panel_x, c.panel_y = me.panel_x, ny
                if ny ~= old_y then
                    c:set_region(regions.single)
                    s.sweeps_left -= 1
                    if s.sweeps_left <= 0 then
                        c:set_region(nil)
                        me:unreserve_panel(me.future_panel_x, me.future_panel_y)
                        obstacle.release_tracking(me)
                        obstacle.unregister(me)
                        battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x18_0000), TOTEM_WARP_OUT_FX)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                end
                field.highlight(me.panel_x, me.panel_y)
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type ShakeThrowState = {
    land_px: number,
    land_py: number,
    ticks: number,
    vz: number,
    pal: number,
}

local SHAKE_SPEED_X = 0x02_E666
local SHAKE_INIT_VZ = 0x02_0666
local SHAKE_GRAVITY = -0x2800

local SHAKE_THROW_KIND = new.kind {
    id = "utility/shake-throw",
    pool = "attack",
    state = { land_px = "i8", land_py = "i8", ticks = "u8", vz = "i32", pal = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: ShakeThrowState
            me.visible = true
            local sprite = me.sprite
            sprite:load(PRISM_THROW_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks = 40
            s.vz = SHAKE_INIT_VZ
            me.vel = Vec3.new(me.facing * SHAKE_SPEED_X, 0, SHAKE_INIT_VZ)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: ShakeThrowState
            local vz = int.i32(s.vz + SHAKE_GRAVITY)
            s.vz = vz
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, math.max(0, int.i32(p.z + vz)))
            s.ticks -= 1
            if s.ticks <= 0 then
                local lx, ly = s.land_px, s.land_py
                if field.valid(lx, ly) then
                    local end_x, end_y = field.center(lx, ly)
                    if field.check(lx, ly, SOLID_PANEL, TOTEM_OCCUPIED) then
                        local doll = battle.spawn(SHAKE_DOLL_KIND)
                        if doll then
                            doll.panel_x, doll.panel_y = lx, ly
                            doll.alliance, doll.flip = me.alliance, me.flip
                            doll:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            ;(doll.state :: ShakeDollState).pal = s.pal
                            obstacle.register(doll, me.alliance, 1)
                        end
                    else
                        -- ROM 0x080E7A60: `14-02` puff + single `collision.thrown_break` fallback hit (`sparks.heavy`, `hit_mod = 3`)!
                        battle.effect(Vec3.new(end_x, end_y, 0), PUFF_FX)
                        battle.hitbox(me, {
                            panel_x = lx,
                            panel_y = ly,
                            element = 0,
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.heavy,
                            target = collision.hits_navis,
                            self_type = collision.thrown_break,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                    end
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_shake_action(id: string, pal: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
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
                battle.play_sound(THROW_SOUND)
                local p = me.pos
                local origin = Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
                local o = battle.spawn(SHAKE_THROW_KIND, origin)
                if o then
                    o.panel_x, o.panel_y = me.panel_x, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    local st = o.state :: ShakeThrowState
                    st.land_px = me.panel_x + me.facing * 3
                    st.land_py = me.panel_y
                    st.pal = pal
                end
            elseif s.timer >= 19 then
                me:exit_attack()
            end
        end,
    }
end

-- 11c. Condor (0x073): A6BE Fam 0x21 sub 1 (`0x080B2F62`, `lockout = 8`):
--      50t windup (`0x28` + `0c-1e` pal 1 anim 0, SFX `0xB4`) -> 7t launch (`0x29` + anim 1) ->
--      intangible (`untouchable`) dash at 14 px/t (`0x2A` + anim 2, SFX `0x94`), hitting 1 panel ahead
--      (`z = 24px`, `sparks.heavy`, `collision.attack`, `hit_mod = 3`) and stopping BEFORE obstacles!
type CondorState = { timer: number, orig_x: number, last_x: number, stage: number }

local function condor_finish_dash(me: Object, s: CondorState)
    s.stage = 3
    s.timer = 0
    me.related1 = nil
    me.panel_x = s.orig_x
    me:set_coordinates_from_panel()
    me:set_animation(anims.MOVE_ARRIVE)
    me:set_status("untouchable", false)
    if me.has_collision then
        me.collision:set_region(regions.single)
        me:update_collision_panels()
    end
end

local function condor_hit_ahead(me: Object)
    local ax = me.panel_x + me.facing
    if field.valid(ax, me.panel_y) then
        local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
        battle.hitbox(me, {
            panel_x = ax,
            panel_y = me.panel_y,
            element = 0,
            z = 0x18_0000,
            region = regions.single,
            hit_effect = sparks.heavy,
            target = collision.hits_navis,
            self_type = collision.attack,
            damage = damage,
            hit_mod = 3,
        })
    end
end

local CONDOR_ACTION = new.action {
    id = "condor/action",
    state = { timer = "u16", orig_x = "u8", last_x = "u8", stage = "u8" },
    update = function(me: Object, s: CondorState)
        if me.step_init == 0 then
            me:set_animation(anims.DASH_WINDUP)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, CONDOR_LOOK, "related", 0)
            battle.play_sound(DASH_SOUND)
            s.timer = 0
            s.orig_x = me.panel_x
            s.last_x = me.panel_x
            s.stage = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.stage == 0 then
            -- ROM 0x080B2FCC `[1] = 0x32` (50 ticks windup for Condor!).
            if s.timer >= 50 then
                s.stage = 1
                s.timer = 0
                me:set_animation(anims.DASH_LAUNCH)
                if me.related1 then
                    me.related1.anim, me.related1.anim_loaded = 1, 0xFF
                end
            end
        elseif s.stage == 1 then
            if s.timer >= 7 then
                s.stage = 2
                s.timer = 0
                me:set_animation(anims.DASH_FLY)
                if me.related1 then
                    me.related1.anim, me.related1.anim_loaded = 2, 0xFF
                end
                battle.play_sound(BURST_SOUND)
                me:set_status("untouchable", true)
                if me.has_collision then
                    me.collision:set_region(nil)
                end
                condor_hit_ahead(me)
                if panel_has_obstacle(me.panel_x + me.facing, me.panel_y) then
                    condor_finish_dash(me, s)
                end
            end
        elseif s.stage == 2 then
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0E_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                condor_finish_dash(me, s)
                return
            end
            if me.panel_x ~= s.last_x then
                s.last_x = me.panel_x
                condor_hit_ahead(me)
                local ax = me.panel_x + me.facing
                if not field.valid(ax, me.panel_y) and not field.valid(me.panel_x, me.panel_y) then
                    condor_finish_dash(me, s)
                    return
                end
                if field.valid(ax, me.panel_y) and panel_has_obstacle(ax, me.panel_y) then
                    condor_finish_dash(me, s)
                    return
                end
            end
        else
            if s.timer >= 4 then
                me.related1 = nil
                me:set_status("untouchable", false)
                me:exit_attack()
            end
        end
    end,
}

-- 11d. Burning (0x074): A6BE Fam 0x24 sub 1 (`0x080B3316` -> Atk 0x3B `0x080DD300`, `lockout = 48`):
--      2-stage `+` fire cross (`10-22` `with_sprite`, `anim 0` 3t -> `anim 1` 15t -> `anim 2` 3t, SFX `0x80` x2)
--      centered 1 panel ahead `(x+dir, y)` (only activates if MegaMan stands on a solid panel; intangible during cast)!
type BurnPillarState = { stage: number, tick: number }

local BURN_PILLAR_KIND = new.kind {
    id = "utility/burning-pillar",
    pool = "attack",
    state = { stage = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(FIRE_PILLAR_SPRITE)
            -- ROM 0x080DD328: `10-22` uses `with_sprite` (`0x08002DB8`), `set_flip(0)`.
            sprite.shadow = "with_sprite"
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local s = me.state :: BurnPillarState
            s.stage = 0
            s.tick = 3
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.fire)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: BurnPillarState
            s.tick -= 1
            if s.tick <= 0 then
                if s.stage == 0 then
                    me.anim, me.anim_loaded = 1, 0xFF
                    s.stage = 1
                    s.tick = 15
                elseif s.stage == 1 then
                    me.anim, me.anim_loaded = 2, 0xFF
                    s.stage = 2
                    s.tick = 3
                else
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function spawn_burn_pillar(me: Object, px: number, py: number, damage: number)
    if not field.valid(px, py) or not field.solid(px, py) then
        return
    end
    local f = battle.spawn(BURN_PILLAR_KIND)
    if f then
        f.panel_x, f.panel_y = px, py
        f.alliance, f.flip = me.alliance, me.flip
        f.element = 1
        f:set_damage_word(damage)
    end
end

type BurnActState = { timer: number, active: boolean }

local BURNING_ACTION = new.action {
    id = "burning/action",
    state = { timer = "u16", active = "bool" },
    update = function(me: Object, s: BurnActState)
        if me.step_init == 0 then
            me:set_animation(anims.THROW_LOW)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            s.active = false
            me.step_init = 4
            return
        end
        s.timer += 1
        local cx = me.panel_x + me.facing
        local cy = me.panel_y
        local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
        if s.timer == 6 then
            -- ROM 0x080B3362: checks if MegaMan's OWN panel is solid before casting!
            if field.solid(me.panel_x, me.panel_y) then
                s.active = true
                me:set_status("untouchable", true)
                spawn_burn_pillar(me, cx, cy, damage)
                battle.play_sound(FLAME_SOUND)
            end
        elseif s.timer == 16 and s.active then
            for _, off in { { 0, -1 }, { 0, 1 }, { me.facing, 0 }, { -me.facing, 0 } } do
                spawn_burn_pillar(me, cx + off[1], cy + off[2], damage)
            end
            battle.play_sound(FLAME_SOUND)
        elseif (s.active and s.timer >= 26) or (not s.active and s.timer >= 18) then
            me:set_status("untouchable", false)
            me:exit_attack()
        end
    end,
}

-- 11e. FireRatn (0x075): A6BE Fam 0x1D sub 4 (`0x080B2BE4`) -> Atk 0x24 (`0x080D9F40`, `lockout = 10`):
--      Places 200-HP stationary Ratton obstacle (`0c-20` pal 0, `shadow = "with_sprite"`, class 1) on panel ahead;
--      sits idle until **ignited by Fire damage OR standing on a Lava panel**, then charges at 10 px/t (`4t/X, 2t/Y`),
--      turning 90 degrees once toward enemy, exploding (`14-00` + SFX `0x76`) for 230 Null dmg!
type FireRatnState = { ignited: boolean, turned: boolean, dir_x: number, dir_y: number, step_ticks: number }

local FIRERATN_OBJ_KIND = new.kind {
    id = "utility/fireratn-obstacle",
    pool = "attack",
    state = { ignited = "bool", turned = "bool", dir_x = "i8", dir_y = "i8", step_ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.check(me.panel_x, me.panel_y, SOLID_PANEL, TOTEM_OCCUPIED) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(RATTON_SPRITE)
            -- ROM 0x080D9F86 & 0x080D9F38: `0c-20` uses `with_sprite` and `palette = 0`, `set_flip(me.alliance)`.
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0 -- Null (Chip 0x075 is Null element, Fire family!)
            me.hp, me.max_hp = 200, 200
            local s = me.state :: FireRatnState
            s.ignited = false
            s.turned = false
            s.dir_x = me.facing
            s.dir_y = 0
            s.step_ticks = 4
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: FireRatnState
            if not s.ignited then
                -- Check Fire damage (`element 1`), standing on `"lava"`, or `obstacle.register` eviction (`me.hp == 0`)!
                local fire_dmg = c:element_damage(1)
                local cur_p = field.panel(me.panel_x, me.panel_y)
                if me.hp == 0 or not field.solid(me.panel_x, me.panel_y) then
                    battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x04_0000), INST_EXPLOSION_FX)
                    if me.hp == 0 then
                        battle.play_sound(BLAST_SOUND)
                    end
                    c:set_region(nil)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                elseif fire_dmg > 0 or (cur_p ~= nil and cur_p.kind == "lava") then
                    s.ignited = true
                    s.step_ticks = 4
                    me.anim, me.anim_loaded = 1, 0xFF
                    me.element = 0
                    me:setup_collision(collision.attack, collision.hits_navis, 3)
                    me.collision:set_hit_effect(sparks.heavy)
                    me.collision:set_region(regions.single)
                else
                    local taken = c.final_damage
                    if bit32.btest(c.hit_flags, 0x02) then
                        me.hp = 0
                    elseif taken > 0 then
                        me:subtract_hp(taken)
                    end
                    if me.hp == 0 then
                        battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x04_0000), INST_EXPLOSION_FX)
                        battle.play_sound(BLAST_SOUND)
                        c:set_region(nil)
                        obstacle.unregister(me)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                end
                c:present()
            else
                -- Ignited FireRatn (`0x080DA07C`): 10 px/t (`4t` per X panel, `2t` per Y panel), highlights panel, explodes on hit!
                if c.hit_flags ~= 0 or me.hp == 0 then
                    battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x04_0000), INST_EXPLOSION_FX)
                    battle.play_sound(BLAST_SOUND)
                    c:set_region(nil)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                field.highlight(me.panel_x, me.panel_y)
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + s.dir_x * 0x0A_0000), int.i32(p.y + s.dir_y * 0x0A_0000), 0)
                local nx, ny = field.panel_at(me.pos.x, me.pos.y, me.alliance)
                me.panel_x, me.panel_y = nx, ny
                if not field.valid(nx, ny) or not field.solid(nx, ny) then
                    battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x04_0000), INST_EXPLOSION_FX)
                    c:set_region(nil)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                s.step_ticks -= 1
                if s.step_ticks <= 0 then
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                    if not s.turned then
                        local opp_side = bit32.bxor(me.alliance, 1)
                        for _, opp in battle.alive_actors(opp_side) do
                            if not opp:status("dead") and opp.panel_y ~= me.panel_y and (opp.panel_x - me.panel_x) * me.facing <= 0 then
                                s.turned = true
                                s.dir_x = 0
                                s.dir_y = if opp.panel_y > me.panel_y then 1 else -1
                                break
                            end
                        end
                    end
                    s.step_ticks = if s.turned then 2 else 4
                end
                c.panel_x, c.panel_y = me.panel_x, me.panel_y
                c:present()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local FIRERATN_ACTION = new.action {
    id = "fireratn/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ActTimer)
        if me.step_init == 0 then
            me:set_animation(anims.THROW_LOW)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 6 then
            battle.play_sound(ZAPRING_SOUND)
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) and field.check(sx, me.panel_y, SOLID_PANEL, TOTEM_OCCUPIED) then
                local r = battle.spawn(FIRERATN_OBJ_KIND)
                if r then
                    r.panel_x, r.panel_y = sx, me.panel_y
                    r.alliance, r.flip = me.alliance, me.flip
                    r.element = 0
                    r:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    obstacle.register(r, me.alliance, 1)
                end
            end
        elseif s.timer >= 18 then
            me:exit_attack()
        end
    end,
}

-- 11f. RockArm1-3 (0x091..0x093): A6BE Fam 0x1C (`0x080B2B60`, `lockout = 32`) -> Atk 0x22 (`0x080D9980`):
--      Drops RockArm (`04-21` pal 0/1/2, `shadow = "ground"`, `anim 1` from z=180 at 8 px/t, SFX `0xD2`, class 1)
--      onto `(x+dir, y)`; on landing switches to `anim 2` slam (step 4 `[0x01]`), breaks landing panel, shakes
--      camera `(2, 30)` + `immobilize_60` on solid panels (`SFX 0x7E`), and launches `10-00` ShockWave (`10/10/8t`
--      per panel, `SFX 0x7A`); stays 60t as breakable obstacle (`14-00` + `0x76` if broken, `14-09` if expired)!
local ROCKWAVE_STEP_TICKS = { 10, 10, 8 }

type RockWaveState = { pal: number, tick: number }

local ROCKARM_WAVE_KIND = new.kind {
    id = "utility/rockarm-wave",
    pool = "attack",
    state = { pal = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: RockWaveState
            me.visible = true
            local sprite = me.sprite
            sprite:load(SHOCKWAVE_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            local anim_idx = math.clamp(s.pal, 0, 2)
            me.anim, me.anim_loaded = anim_idx, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.tick = ROCKWAVE_STEP_TICKS[s.pal + 1] or 10
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.breaking, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(SHOCKWAVE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: RockWaveState
            s.tick -= 1
            if s.tick <= 0 then
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) or not field.solid(nx, me.panel_y) then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                s.tick = ROCKWAVE_STEP_TICKS[s.pal + 1] or 10
                me.anim, me.anim_loaded = math.clamp(s.pal, 0, 2), 0xFF
                c.panel_x, c.panel_y = nx, me.panel_y
                c:set_region(regions.single)
                battle.play_sound(SHOCKWAVE_SOUND)
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type RockArmObjState = { pal: number, stage: number, tick: number }

local ROCKARM_OBJ_KIND = new.kind {
    id = "utility/rockarm-object",
    pool = "attack",
    state = { pal = "u8", stage = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: RockArmObjState
            me.visible = true
            local sprite = me.sprite
            sprite:load(ROCKARM_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = s.pal
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 1, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0xB4_0000) -- z = 180
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 0xFFFF, 0xFFFF
            s.stage = 0
            s.tick = 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.attack_object, collision.hit_by_other_side, 3)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            local broken_by_hit = bit32.btest(c.hit_flags, 0x02)
            if battle.over() or me.hp == 0 or broken_by_hit then
                c:set_region(nil)
                me:unreserve_panel(me.future_panel_x, me.future_panel_y)
                obstacle.release_tracking(me)
                obstacle.unregister(me)
                if me.hp == 0 or broken_by_hit then
                    battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x0C_0000), TOTEM_BLAST_FX)
                    battle.play_sound(BLAST_SOUND)
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.hp = 0xFFFF
            if battle.dimmed() then
                c:present()
                return
            end
            if bit32.btest(c.hit_flags, 0x3E00_0000) then
                c:set_region(nil)
            end
            local s = me.state :: RockArmObjState
            if s.stage == 0 then
                local p = me.pos
                local nz = int.i32(p.z - 0x08_0000)
                if nz <= 0 then
                    me.pos = Vec3.new(p.x, p.y, 0)
                    if not field.solid(me.panel_x, me.panel_y) then
                        c:set_region(nil)
                        obstacle.unregister(me)
                        battle.effect(Vec3.new(p.x, p.y, 0x0C_0000), TOTEM_BLAST_FX)
                        battle.play_sound(BLAST_SOUND)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    c:set_region(regions.single)
                    me.anim, me.anim_loaded = 2, 0xFF
                    s.stage = 1
                    s.tick = 4
                else
                    me.pos = Vec3.new(p.x, p.y, nz)
                end
            elseif s.stage == 1 then
                s.tick -= 1
                if s.tick <= 0 then
                    -- Slam trigger (`[0x01]` on `04-21` anim 2): break panel, shake, immobilize solid panels, launch wave!
                    battle.hitbox(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = BREAK_ELEM,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.heavy,
                        target = collision.hits_navis,
                        self_type = collision.breaking,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.hitbox(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 5,
                        z = 0,
                        region = regions.solid,
                        hit_effect = nil,
                        target = collision.hits_navis,
                        self_type = collision.guard_breaking,
                        damage = 0,
                        stamina = 0,
                        hit_mod = 0,
                        status = statuses.immobilize_60,
                    })
                    field.break_panel(me.panel_x, me.panel_y, nil)
                    battle.effect(me.pos, GROUND_CRACK_FX)
                    battle.play_sound(CRACK_SHOT_SOUND)
                    battle.shake_camera(2, 30)
                    local wx = me.panel_x + me.facing
                    if field.valid(wx, me.panel_y) and field.solid(wx, me.panel_y) then
                        local w = battle.spawn(ROCKARM_WAVE_KIND)
                        if w then
                            w.panel_x, w.panel_y = wx, me.panel_y
                            w.alliance, w.flip = me.alliance, me.flip
                            w.element = BREAK_ELEM
                            w:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            ;(w.state :: RockWaveState).pal = s.pal
                        end
                    end
                    s.stage = 2
                    s.tick = 60
                end
            else
                s.tick -= 1
                if s.tick <= 0 then
                    c:set_region(nil)
                    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
                    obstacle.release_tracking(me)
                    obstacle.unregister(me)
                    battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x0C_0000), TOTEM_WARP_OUT_FX)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_rockarm_action(id: string, pal: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.FLAMETHROWER)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 1 then
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local o = battle.spawn(ROCKARM_OBJ_KIND)
                    if o then
                        o.panel_x, o.panel_y = sx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = BREAK_ELEM
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(o.state :: RockArmObjState).pal = pal
                        obstacle.register(o, me.alliance, 1)
                        battle.play_sound(SNAKE_SOUND)
                    end
                end
            elseif s.timer >= 20 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 12. Needler1-3 (0x09A..0x09C) & Team1 (0x084) / Team2 (0x0A9)
--     - Needler1-3 (Dim 0x28 `0x080FB35C` -> Atk 0x5C `0x080E1688` + Atk 0x5B `0x080E153C`):
--       `04-1e` pal 0/1/2 (`shadow = "ground"`, HP 10/50/100, 6000t, class 1, `own_body`);
--       rolls forward (`5/7/9 px/t`) while owner holds `A`, stopping on `A` release for 260t and firing
--       simultaneous 3-direction needles (forward `6/7/8 px/t`, up `-3 px/t`, down `+3 px/t`, `SFX 0x7D`,
--       `hit_mod = 0` on Needler2 and `3` on Needler1/3)!
--     - Team1 / Team2 (Dim 0x3F `0x080FD0BC` -> Atk 0x8D `0x080E8E14`, `04-26` pal 0/4, `shadow = "ground"`,
--       40 HP, 300t/600t life, class 1, `own_body`):
--       Team1 speeds up (`60->35->30->25->20t`) as owner takes hits & fires `10-28` (`SFX 0xB6`).
--       Team2 heals owner 500 HP + `0c-06` `HEAL_FX` + `SFX 0x72` whenever owner HP <= 25% max HP (60t blink CD)!
-- =============================================================================
local NEEDLER_HP: { number } = { 10, 50, 100 }
local NEEDLER_ROLL_VX: { number } = { 0x05_0000, 0x07_0000, 0x09_0000 }
local NEEDLE_SHOT_VX: { number } = { 0x06_0000, 0x07_0000, 0x08_0000 }
local NEEDLE_SHOT_VY = 0x03_0000

type NeedleShotState = { vx: number, vy: number, hit_mod: number }

local NEEDLER_SHOT_KIND = new.kind {
    id = "utility/needler-shot",
    pool = "attack",
    state = { vx = "i32", vy = "i32", hit_mod = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: NeedleShotState
            me.visible = true
            local sprite = me.sprite
            sprite:load(NEEDLER_DART_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            local dart_anim = if s.vy < 0 then 1 elseif s.vy > 0 then 2 else 0
            me.anim, me.anim_loaded = dart_anim, 0xFF
            local nx, ny = field.panel_at(me.pos.x, me.pos.y, me.alliance)
            if not field.valid(nx, ny) then
                me:free()
                return
            end
            me.panel_x, me.panel_y = nx, ny
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, s.hit_mod)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: NeedleShotState
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + s.vx), int.i32(p.y + s.vy), p.z)
            local nx, ny = field.panel_at(me.pos.x, me.pos.y, me.alliance)
            me.panel_x, me.panel_y = nx, ny
            if not field.valid(nx, ny) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = nx, ny
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type NeedlerObjState = {
    tier: number,
    stage: number,
    stopped: boolean,
    cd: number,
    step_ticks: number,
    deploy_life: number,
    shot3: Object?,
}

local function needler_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    battle.effect(me.pos, INST_EXPLOSION_FX)
    battle.play_sound(BLAST_SOUND)
    me.visible = false
    me:set_lifecycle("destroy")
end

local function spawn_needle_volley(me: Object, tier: number)
    local vx_mag = NEEDLE_SHOT_VX[tier] or 0x06_0000
    local hit_mod = if tier == 2 then 0 else 3 -- ROM 0x080AE990 bit 0x80: Needler2 has no hitstun/i-frames!
    local dmg_word = int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16)))
    local p = me.pos
    local specs = {
        { ox = me.facing * 0x15_0000, oy = 0, vx = me.facing * vx_mag, vy = 0 },
        { ox = 0, oy = -0x0D_0000, vx = 0, vy = -NEEDLE_SHOT_VY },
        { ox = 0, oy = 0x0D_0000, vx = 0, vy = NEEDLE_SHOT_VY },
    }
    for i, sp in specs do
        local n = battle.spawn(NEEDLER_SHOT_KIND, Vec3.new(int.i32(p.x + sp.ox), int.i32(p.y + sp.oy), 0x10_0000))
        if n then
            n.alliance, n.flip = me.alliance, me.flip
            n.element = 0
            n:set_damage_word(dmg_word)
            local ns = n.state :: NeedleShotState
            ns.vx = sp.vx
            ns.vy = sp.vy
            ns.hit_mod = hit_mod
            if i == 1 then
                me.related1 = n
            elseif i == 2 then
                me.related2 = n
            else
                local ms = me.state :: NeedlerObjState
                ms.shot3 = n
            end
        end
    end
    battle.play_sound(SPREADER_SOUND)
end

local NEEDLER_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, TOTEM_OCCUPIED) then
            me:set_action(2)
            return
        end
        local s = me.state :: NeedlerObjState
        me.anim, me.anim_loaded = 0, 0xFF
        me.collision:set_region(regions.single)
        s.stage = 0
        s.cd = 10
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = needler_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.slide,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        if battle.dimmed() then
            return
        end
        local s = me.state :: NeedlerObjState
        if s.stage == 0 then
            me.anim, me.anim_loaded = 1, 0xFF
            s.stage = 1
        elseif s.stage == 1 then
            s.cd -= 1
            if s.cd <= 0 then
                if s.stopped then
                    me.anim, me.anim_loaded = 0, 0xFF
                    s.deploy_life = 260
                    s.cd = 20
                    s.stage = 3
                else
                    local vx = NEEDLER_ROLL_VX[s.tier] or 0x05_0000
                    s.step_ticks = math.max(1, int.tdiv(0x28_0000, vx))
                    me.anim, me.anim_loaded = 2, 0xFF
                    s.stage = 2
                end
            end
        elseif s.stage == 2 then
            local vx = NEEDLER_ROLL_VX[s.tier] or 0x05_0000
            s.step_ticks -= 1
            if s.step_ticks <= 0 then
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                if s.stopped then
                    me.anim, me.anim_loaded = 0, 0xFF
                    s.deploy_life = 260
                    s.cd = 20
                    s.stage = 3
                    return
                end
                s.step_ticks = math.max(1, int.tdiv(0x28_0000, vx))
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * vx), p.y, 0)
            local nx, ny = field.panel_at(me.pos.x, me.pos.y, me.alliance)
            me.panel_x, me.panel_y = nx, ny
            me.future_panel_x, me.future_panel_y = nx, ny
            me.collision.panel_x, me.collision.panel_y = nx, ny
            if not field.valid(nx, ny) or not field.solid(nx, ny) then
                me:set_action(2)
                return
            end
        else
            s.deploy_life -= 1
            if s.deploy_life < 0 then
                me:set_action(2)
                return
            end
            local live1 = me.related1 ~= nil and me.related1.active
            local live2 = me.related2 ~= nil and me.related2.active
            local live3 = s.shot3 ~= nil and s.shot3.active
            if live1 or live2 or live3 then
                return
            end
            s.cd -= 1
            if s.cd <= 0 then
                s.cd = 10
                spawn_needle_volley(me, s.tier)
            end
        end
    end,
}

local function needler_check_hold(me: Object, s: NeedlerObjState)
    if s.stopped then
        return
    end
    local owner = battle.player(me.alliance)
    if not owner or owner:status("dead") then
        s.stopped = true
        return
    end
    local a_held = if battle.dimmed() then owner:dimmed_held("a") else owner:held("a")
    if not a_held then
        s.stopped = true
    end
end

local NEEDLER_KIND = new.kind {
    id = "utility/needler-turret",
    pool = "attack",
    state = { tier = "u8", stage = "u8", stopped = "bool", cd = "u8", step_ticks = "u8", deploy_life = "u16", shot3 = "object" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: NeedlerObjState
            local hp = NEEDLER_HP[s.tier] or 10
            me.visible = true
            local sprite = me.sprite
            sprite:load(NEEDLER_SPRITE)
            -- ROM 0x080E16BC: `04-1e` part 0 is a 32x16 ground shadow (`shadow = "ground"`), `own_body` (`keeps_damage`).
            sprite.shadow = "ground"
            sprite.palette = math.max(0, s.tier - 1)
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = hp, hp
            me.timer = 6000
            s.stage = 0
            s.stopped = false
            s.cd = 10
            s.step_ticks = 8
            s.deploy_life = 260
            needler_check_hold(me, s)
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_body, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            local fn0 = NEEDLER_ACTIONS[0]
            if fn0 then
                fn0(me)
            end
            if me.has_collision then
                me.collision:present()
            end
        elseif l == "update" then
            local s = me.state :: NeedlerObjState
            needler_check_hold(me, s)
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me, "keeps_damage")
            me:hit_spark()
            obstacle.tick_lifetime(me)
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = NEEDLER_ACTIONS[a]
                if fn then
                    fn(me)
                end
            end
            me:update_sprite()
            if me.has_collision then
                me.collision:present()
            end
        else
            me:destroy()
        end
    end,
}

type NeedlerCtrlState = { tier: number, tx: number, ty: number }

local NEEDLER_CTRL = new.kind {
    id = "utility/needler-controller",
    pool = "effect",
    state = { tier = "u8", tx = "i8", ty = "i8" },
    update = dimming_chips.phases {
        name = "Needler",
        effect = function(me: Object)
            local s = me.state :: NeedlerCtrlState
            if me.phase == 0 then
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local ux = if user then user.panel_x else me.panel_x
                local uy = if user then user.panel_y else me.panel_y
                local tx, ty = ux + dir, uy
                s.tx, s.ty = tx, ty
                local cx = (40 * tx - 140) * 0x10000
                local cy = (24 * ty - 20) * 0x10000
                inst_dim_effect(Vec3.new(cx, cy, 0x10_0000), INST_WARP_IN_FX)
                battle.play_sound(APPEAR_SOUND)
                me.timer = 2
                me.phase = 4
                return
            elseif me.phase == 4 then
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t > 0 then
                    return
                end
                local tx, ty = s.tx, s.ty
                if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, TOTEM_OCCUPIED) then
                    local o = battle.spawn(NEEDLER_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = me.alliance, 0
                        o.run_while_dimmed = true
                        o:set_damage_word(dimming_chips.damage_plus(me, 0))
                        ;(o.state :: NeedlerObjState).tier = s.tier
                        obstacle.register(o, me.alliance, 1)
                    end
                else
                    local cx = (40 * tx - 140) * 0x10000
                    local cy = (24 * ty - 20) * 0x10000
                    inst_dim_effect(Vec3.new(cx, cy, 0x10_0000), INST_WARP_OUT_FX)
                end
                me.timer = 30
                me.phase = 8
                return
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function needler_hook(tier: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(NEEDLER_CTRL, user, spec, true)
        if o then
            (o.state :: NeedlerCtrlState).tier = tier
        end
        return o
    end
end

-- Team1 projectile (`Atk 0x49` `0x080DF264`, 10 dmg, `collision.breaking`, `hit_mod = 3`)
type TeamShotState = { stage: number, ticks: number }

local TEAM_SHOT_KIND = new.kind {
    id = "utility/team-shot",
    pool = "attack",
    state = { stage = "u8", ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(TEAM_TRAP_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.element = 0
            local s = me.state :: TeamShotState
            s.stage = 0
            s.ticks = 30
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.breaking, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.aqua)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: TeamShotState
            s.ticks -= 1
            if s.stage == 0 then
                if s.ticks <= 0 then
                    me.anim, me.anim_loaded = 1, 0xFF
                    c:set_region(regions.single)
                    s.stage = 1
                    s.ticks = 40
                end
            else
                if s.ticks <= 0 then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local TEAM1_CDS: { number } = { 60, 35, 30, 25, 20 }

type TeamObjState = {
    mode: number,
    cd: number,
    speed_lvl: number,
    scan_row: number,
    blink_cd: number,
    last_owner_hp: number,
}

local function team_pick_target(me: Object, s: TeamObjState): (number?, number?)
    local opp_side = bit32.bxor(me.alliance, 1)
    for _ = 1, 3 do
        s.scan_row = (s.scan_row % 3) + 1
        local row = s.scan_row
        for _, opp in battle.alive_actors(opp_side) do
            if not opp:status("dead") and opp.panel_y == row and field.valid(opp.panel_x, row) and field.solid(opp.panel_x, row) then
                return opp.panel_x, row
            end
        end
    end
    return nil, nil
end

local function team_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    if me.hp == 0 then
        battle.effect(me.pos, INST_EXPLOSION_FX)
        battle.play_sound(BLAST_SOUND)
    else
        battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), INST_WARP_OUT_FX)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local TEAM_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, TOTEM_OCCUPIED) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = team_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.slide,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        if battle.dimmed() then
            return
        end
        local s = me.state :: TeamObjState
        local owner = battle.player(me.alliance)
        local took_damage = false
        if owner and not owner:status("dead") then
            if owner.hp < s.last_owner_hp then
                took_damage = true
                if s.speed_lvl < 4 then
                    s.speed_lvl += 1
                end
            end
            s.last_owner_hp = owner.hp
        end
        if s.mode == 1 then
            if s.cd > 1 then
                s.cd -= 1
                return
            end
            local tx, ty = team_pick_target(me, s)
            if tx ~= nil and ty ~= nil then
                local shot = battle.spawn(TEAM_SHOT_KIND)
                if shot then
                    shot.panel_x, shot.panel_y = tx, ty
                    shot.alliance, shot.flip = me.alliance, me.flip
                    shot:set_damage_word(int.u32(bit32.bor(math.max(10, me.damage), bit32.lshift(me.stamina, 16))))
                end
                battle.play_sound(ARRIVE_SOUND)
            end
            s.cd = TEAM1_CDS[s.speed_lvl + 1] or 20
        else
            -- Team2 (`0x080E8FB0`): 60t blink cooldown; when owner takes damage & HP <= 25% max HP, heals 500 HP + `0c-06` + `0x72`!
            if s.blink_cd > 0 then
                s.blink_cd -= 1
                me.visible = bit32.btest(s.blink_cd, 2)
            end
            if took_damage and owner and not owner:status("dead") and owner.hp > 0 and owner.hp <= math.floor(owner.max_hp / 4) then
                owner:heal(500, true)
                battle.effect(owner.pos, HEAL_FX)
                battle.play_sound(RECOVER_SOUND)
                s.blink_cd = 60
            end
        end
    end,
}

local TEAM_KIND = new.kind {
    id = "utility/team-ally",
    pool = "attack",
    state = { mode = "u8", cd = "u8", speed_lvl = "u8", scan_row = "u8", blink_cd = "u8", last_owner_hp = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: TeamObjState
            me.visible = true
            local sprite = me.sprite
            sprite:load(TEAM_SPRITE)
            -- ROM 0x080E8E48: `04-26` part 0 is a 32x16 ground shadow (`shadow = "ground"`), `own_body` (`keeps_damage`).
            sprite.shadow = "ground"
            sprite.palette = if s.mode == 2 then 4 else 0
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 40, 40
            me.timer = if s.mode == 2 then 600 else 300
            s.cd = 35
            s.speed_lvl = 0
            s.scan_row = 0
            s.blink_cd = 0
            local owner = battle.player(me.alliance)
            s.last_owner_hp = if owner then owner.hp else 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_body, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            local fn0 = TEAM_ACTIONS[0]
            if fn0 then
                fn0(me)
            end
            if me.has_collision then
                me.collision:present()
            end
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me, "keeps_damage")
            me:hit_spark()
            obstacle.tick_lifetime(me)
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = TEAM_ACTIONS[a]
                if fn then
                    fn(me)
                end
            end
            me:update_sprite()
            if me.has_collision then
                me.collision:present()
            end
        else
            me:destroy()
        end
    end,
}

type TeamState = { mode: number, tx: number, ty: number }

local TEAM_CTRL = new.kind {
    id = "utility/team-controller",
    pool = "effect",
    state = { mode = "u8", tx = "i8", ty = "i8" },
    update = dimming_chips.phases {
        name = "Team",
        effect = function(me: Object)
            local s = me.state :: TeamState
            if me.phase == 0 then
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local ux = if user then user.panel_x else me.panel_x
                local uy = if user then user.panel_y else me.panel_y
                local tx, ty = ux + dir, uy
                s.tx, s.ty = tx, ty
                local cx = (40 * tx - 140) * 0x10000
                local cy = (24 * ty - 20) * 0x10000
                inst_dim_effect(Vec3.new(cx, cy, 0x10_0000), INST_WARP_IN_FX)
                battle.play_sound(APPEAR_SOUND)
                me.timer = 2
                me.phase = 4
                return
            elseif me.phase == 4 then
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t > 0 then
                    return
                end
                local tx, ty = s.tx, s.ty
                if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, TOTEM_OCCUPIED) then
                    local o = battle.spawn(TEAM_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = me.alliance, 0
                        o.run_while_dimmed = true
                        o:set_damage_word(dimming_chips.damage_plus(me, 0))
                        ;(o.state :: TeamObjState).mode = s.mode
                        obstacle.register(o, me.alliance, 1)
                    end
                else
                    local cx = (40 * tx - 140) * 0x10000
                    local cy = (24 * ty - 20) * 0x10000
                    inst_dim_effect(Vec3.new(cx, cy, 0x10_0000), INST_WARP_OUT_FX)
                end
                me.timer = 30
                me.phase = 8
                return
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function team_hook(mode: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(TEAM_CTRL, user, spec, true)
        if o then
            local st = o.state :: TeamState
            st.mode = mode
        end
        return o
    end
end

-- =============================================================================
-- 13. Virus-Breeder Standard Chips (9 chips -> real dimmed virus summons in `viruses.luau`!):
-- Mettaur, Bunny, Spikey, Swordy, Jelly, Mushy, Momogra, KillrEye, Scuttlst.
-- =============================================================================
local virus_hook = viruses.hook

-- =============================================================================
-- Chip Definitions (52 chips, exact metadata from compat/chips.toml)
-- =============================================================================
local chips: { [string]: Chip } = {
    grabback = {
        codes = { "A", "E", "I", "K", "N" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 2,
        mb = 10,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dimming_chips.spawn(GRAB_REVENGE_CTRL, user, spec)
        end,
    },
    grabrvng = {
        codes = { "C", "G", "P", "R", "Y" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 3,
        mb = 30,
        damage = 80,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dimming_chips.spawn(GRAB_REVENGE_CTRL, user, spec)
        end,
    },
    nrthwind = {
        codes = { "A", "C", "N", "S", "Z" },
        element = "null",
        family = "wind",
        class = "standard",
        rarity = 3,
        mb = 43,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "standard_library", "library" },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dimming_chips.spawn(NRTHWIND_CTRL, user, spec)
        end,
    },
    fanfare = {
        codes = { "C", "E", "G", "L", "Y", "*" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 2,
        mb = 32,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "standard_library", "library" },
        dimming = inst_hook(1),
    },
    discord = {
        codes = { "D", "F", "N", "T", "Z", "*" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 2,
        mb = 38,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "standard_library", "library" },
        dimming = inst_hook(2),
    },
    timpani = {
        codes = { "A", "N", "Q", "U", "W", "*" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 2,
        mb = 42,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "standard_library", "library" },
        dimming = inst_hook(3),
    },
    panic = {
        action = PANIC_ACTION,
        codes = { "A", "C", "L", "R", "Z", "*" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 2,
        mb = 14,
        damage = 0,
        hit_param = 0,
        lockout = 16,
        flags = { "standard_library", "library" },
    },
    rndmmetr = {
        codes = { "E", "I", "S", "V", "Z" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 2,
        mb = 28,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = meteor_hook(1),
    },
    holemetr = {
        codes = { "C", "H", "J", "N", "Q" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 2,
        mb = 48,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = meteor_hook(2),
    },
    shotmetr = {
        codes = { "A", "D", "F", "S", "Y" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 2,
        mb = 38,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = meteor_hook(3),
    },
    lavacan1 = {
        action = make_lavacan_action("lavacan1/action", 1, false),
        codes = { "A", "G", "S", "T", "V" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 0,
        mb = 34,
        damage = 90,
        hit_param = 0,
        lockout = 10,
        flags = { "has_damage", "standard_library", "library" },
    },
    lavacan2 = {
        action = make_lavacan_action("lavacan2/action", 2, false),
        codes = { "B", "D", "F", "M", "O" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 1,
        mb = 42,
        damage = 120,
        hit_param = 0,
        lockout = 10,
        flags = { "has_damage", "standard_library", "library" },
    },
    lavacan3 = {
        action = make_lavacan_action("lavacan3/action", 3, false),
        codes = { "E", "H", "J", "R", "W" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 2,
        mb = 60,
        damage = 150,
        hit_param = 0,
        lockout = 10,
        flags = { "has_damage", "standard_library", "library" },
    },
    volcano = {
        action = VOLCANO_ACTION,
        codes = { "A", "G", "J", "Y", "Z" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 3,
        mb = 75,
        damage = 150,
        hit_param = 0,
        lockout = 10,
        flags = { "has_damage", "standard_library", "library" },
    },
    iceball = {
        action = make_elem_ball_action("iceball/action", true),
        codes = { "F", "I", "M", "Q", "S", "*" },
        element = "aqua",
        family = "aqua",
        class = "standard",
        rarity = 2,
        mb = 18,
        damage = 120,
        hit_param = 0,
        lockout = 60,
        flags = { "has_damage", "standard_library", "library" },
    },
    lavaball = {
        action = make_elem_ball_action("lavaball/action", false),
        codes = { "B", "C", "H", "N", "W", "*" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 2,
        mb = 20,
        damage = 140,
        hit_param = 0,
        lockout = 60,
        flags = { "has_damage", "standard_library", "library" },
    },
    airstrm1 = {
        action = make_airstrm_action("airstrm1/action", 1, 100),
        codes = { "A", "F", "H", "O", "S" },
        element = "null",
        family = "wind",
        class = "standard",
        rarity = 0,
        mb = 26,
        damage = 50,
        hit_param = 0,
        lockout = 60,
        flags = { "has_damage", "standard_library", "library" },
    },
    airstrm2 = {
        action = make_airstrm_action("airstrm2/action", 2, 80),
        codes = { "C", "G", "H", "M", "W" },
        element = "null",
        family = "wind",
        class = "standard",
        rarity = 1,
        mb = 35,
        damage = 60,
        hit_param = 0,
        lockout = 60,
        flags = { "has_damage", "standard_library", "library" },
    },
    airstrm3 = {
        action = make_airstrm_action("airstrm3/action", 3, 60),
        codes = { "A", "G", "I", "N", "V" },
        element = "null",
        family = "wind",
        class = "standard",
        rarity = 2,
        mb = 44,
        damage = 70,
        hit_param = 0,
        lockout = 60,
        flags = { "has_damage", "standard_library", "library" },
    },
    totem1 = {
        action = make_totem_action("totem1/action", 1),
        codes = { "G", "H", "M", "O", "V" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 0,
        mb = 29,
        damage = 100,
        hit_param = 0,
        lockout = 16,
        flags = { "has_damage", "standard_library", "library" },
    },
    totem2 = {
        action = make_totem_action("totem2/action", 2),
        codes = { "A", "C", "E", "T", "Z" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 1,
        mb = 38,
        damage = 140,
        hit_param = 0,
        lockout = 16,
        flags = { "has_damage", "standard_library", "library" },
    },
    totem3 = {
        action = make_totem_action("totem3/action", 3),
        codes = { "D", "I", "K", "N", "Q" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 2,
        mb = 47,
        damage = 180,
        hit_param = 0,
        lockout = 16,
        flags = { "has_damage", "standard_library", "library" },
    },
    spice1 = {
        action = make_spice_action("spice1/action"),
        codes = { "B", "D", "I", "S", "Z", "*" },
        element = "wood",
        family = "wood",
        class = "standard",
        rarity = 0,
        mb = 22,
        damage = 80,
        hit_param = 0,
        lockout = 64,
        flags = { "has_damage", "standard_library", "library" },
    },
    spice2 = {
        action = make_spice_action("spice2/action"),
        codes = { "C", "F", "I", "K", "R" },
        element = "wood",
        family = "wood",
        class = "standard",
        rarity = 1,
        mb = 34,
        damage = 110,
        hit_param = 0,
        lockout = 64,
        flags = { "has_damage", "standard_library", "library" },
    },
    spice3 = {
        action = make_spice_action("spice3/action"),
        codes = { "D", "F", "J", "O", "Q" },
        element = "wood",
        family = "wood",
        class = "standard",
        rarity = 2,
        mb = 46,
        damage = 140,
        hit_param = 0,
        lockout = 64,
        flags = { "has_damage", "standard_library", "library" },
    },
    crsshld1 = {
        action = make_crsshld_action("crsshld1/action", 1),
        codes = { "A", "C", "H", "L", "P", "*" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 0,
        mb = 25,
        damage = 160,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "standard_library", "library" },
    },
    crsshld2 = {
        action = make_crsshld_action("crsshld2/action", 2),
        codes = { "B", "C", "L", "S", "T" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 1,
        mb = 33,
        damage = 210,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "standard_library", "library" },
    },
    crsshld3 = {
        action = make_crsshld_action("crsshld3/action", 3),
        codes = { "C", "E", "L", "N", "R" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 2,
        mb = 41,
        damage = 260,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "standard_library", "library" },
    },
    geyser = {
        action = GEYSER_ACTION,
        codes = { "B", "C", "L", "S", "W" },
        element = "aqua",
        family = "aqua",
        class = "standard",
        rarity = 3,
        mb = 22,
        damage = 200,
        hit_param = 0,
        lockout = 60,
        flags = { "has_damage", "standard_library", "library" },
    },
    shake1 = {
        action = make_shake_action("shake1/action", 0),
        codes = { "E", "G", "R", "S", "U" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 0,
        mb = 34,
        damage = 90,
        hit_param = 0,
        lockout = 30,
        flags = { "has_damage", "standard_library", "library" },
    },
    shake2 = {
        action = make_shake_action("shake2/action", 1),
        codes = { "B", "F", "I", "L", "Q" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 1,
        mb = 40,
        damage = 110,
        hit_param = 0,
        lockout = 30,
        flags = { "has_damage", "standard_library", "library" },
    },
    shake3 = {
        action = make_shake_action("shake3/action", 2),
        codes = { "D", "M", "R", "T", "Z" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 2,
        mb = 50,
        damage = 140,
        hit_param = 0,
        lockout = 30,
        flags = { "has_damage", "standard_library", "library" },
    },
    condor = {
        action = CONDOR_ACTION,
        codes = { "B", "I", "L", "S", "Z" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 3,
        mb = 44,
        damage = 180,
        hit_param = 0,
        lockout = 8,
        flags = { "has_damage", "standard_library", "library" },
    },
    burning = {
        action = BURNING_ACTION,
        codes = { "A", "F", "L", "R", "S" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 3,
        mb = 42,
        damage = 150,
        hit_param = 0,
        lockout = 48,
        flags = { "has_damage", "standard_library", "library" },
    },
    fireratn = {
        action = FIRERATN_ACTION,
        codes = { "B", "F", "H", "M", "Y" },
        element = "null",
        family = "fire",
        class = "standard",
        rarity = 2,
        mb = 35,
        damage = 230,
        hit_param = 0,
        lockout = 10,
        flags = { "has_damage", "standard_library", "library" },
    },
    rockarm1 = {
        action = make_rockarm_action("rockarm1/action", 0),
        codes = { "D", "H", "J", "O", "P", "*" },
        element = "null",
        family = "break",
        class = "standard",
        rarity = 0,
        mb = 23,
        damage = 100,
        hit_param = 0,
        lockout = 32,
        flags = { "has_damage", "standard_library", "library" },
    },
    rockarm2 = {
        action = make_rockarm_action("rockarm2/action", 1),
        codes = { "G", "M", "P", "S", "V", "*" },
        element = "null",
        family = "break",
        class = "standard",
        rarity = 1,
        mb = 35,
        damage = 150,
        hit_param = 0,
        lockout = 32,
        flags = { "has_damage", "standard_library", "library" },
    },
    rockarm3 = {
        action = make_rockarm_action("rockarm3/action", 2),
        codes = { "C", "I", "L", "T", "Z" },
        element = "null",
        family = "break",
        class = "standard",
        rarity = 2,
        mb = 47,
        damage = 200,
        hit_param = 0,
        lockout = 32,
        flags = { "has_damage", "standard_library", "library" },
    },
    needler1 = {
        codes = { "I", "J", "M", "R", "S" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 0,
        mb = 32,
        damage = 30,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = needler_hook(1),
    },
    needler2 = {
        codes = { "F", "H", "M", "T", "V" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 1,
        mb = 52,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = needler_hook(2),
    },
    needler3 = {
        codes = { "D", "L", "O", "U", "Z" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 2,
        mb = 72,
        damage = 50,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = needler_hook(3),
    },
    team1 = {
        codes = { "A", "C", "E", "T", "Z", "*" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 1,
        mb = 16,
        damage = 10,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = team_hook(1),
    },
    team2 = {
        codes = { "D", "L", "P", "S", "Z", "*" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 1,
        mb = 20,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "standard_library", "library" },
        dimming = team_hook(2),
    },
    mettaur = {
        codes = { "E", "L", "M", "O", "T" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 4,
        mb = 30,
        damage = 90, -- A6BE `0x0800D764[0]` (40) + max BugFrag feed (+50 at `0x0800D78A`)
        hit_param = 0,
        lockout = 2, -- A6BE `0x0804751E` (`EndPlayerChipAction_Lockout(2)`)
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        dimming = virus_hook(1),
    },
    bunny = {
        codes = { "A", "B", "I", "R", "L" },
        element = "elec",
        family = "elec",
        class = "standard",
        rarity = 4,
        mb = 32,
        damage = 110, -- A6BE `0x0800D764[4]` (60) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        dimming = virus_hook(2),
    },
    spikey = {
        codes = { "A", "E", "G", "R", "U" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 4,
        mb = 34,
        damage = 100, -- A6BE `0x0800D764[12]` (50) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        dimming = virus_hook(3),
    },
    swordy = {
        codes = { "D", "I", "O", "S", "W" },
        element = "null",
        family = "sword",
        class = "standard",
        rarity = 4,
        mb = 30,
        damage = 170, -- A6BE `0x0800D764[8]` (120) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        dimming = virus_hook(4),
    },
    jelly = {
        codes = { "E", "J", "L", "R", "Y" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 4,
        mb = 46,
        damage = 100, -- A6BE `0x0800D764[20]` (50) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        dimming = virus_hook(5),
    },
    mushy = {
        codes = { "C", "H", "M", "S", "Y" },
        element = "wood",
        family = "wood",
        class = "standard",
        rarity = 4,
        mb = 38,
        damage = 110, -- A6BE `0x0800D764[16]` (60) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        dimming = virus_hook(6),
    },
    momogra = {
        codes = { "G", "M", "O", "R", "U" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 4,
        mb = 38,
        damage = 140, -- A6BE `0x0800D764[28]` (90) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        dimming = virus_hook(7),
    },
    killreye = {
        codes = { "E", "I", "K", "L", "R" },
        element = "elec",
        family = "elec",
        class = "standard",
        rarity = 4,
        mb = 50,
        damage = 150, -- A6BE `0x0800D764[24]` (100) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        dimming = virus_hook(8),
    },
    scuttlst = {
        codes = { "A", "D", "E", "M", "R" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 4,
        mb = 52,
        damage = 150, -- A6BE `0x0800D764[32]` (100) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        dimming = virus_hook(9),
    },
}

return chips
