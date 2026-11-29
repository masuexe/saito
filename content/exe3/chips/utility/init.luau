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
local dimming_chips = require("@exelib/dimming")
local element = require("@exelib/element")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")
local viruses = require("@self/viruses")

local HIT_SPARKS = asset.sprite("hit-sparks")
local FIRE_FX = new.effect { sprite = HIT_SPARKS, anim = 2, palette = 0, steps = 16 }
local ELEC_FX = new.effect { sprite = HIT_SPARKS, anim = 4, palette = 0, steps = 14 }
local WOOD_FX = new.effect { sprite = HIT_SPARKS, anim = 5, palette = 0, steps = 16 }
local WIND_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 12 }
local TORNADO_FX = new.effect { sprite = asset.sprite("tornado"), anim = 0, palette = 0, steps = 12 }
local METEOR_FX = new.effect { sprite = asset.sprite("fireball"), anim = 0, palette = 0, steps = 15 }
local LAVACAN_FX = new.effect { sprite = asset.sprite("lavacan"), anim = 0, palette = 0, steps = 17 }
local VOLCANO_FX = new.effect { sprite = asset.sprite("lavacan"), anim = 1, palette = 0, steps = 14 }
local ICE_FX = new.effect { sprite = asset.sprite("ice"), anim = 1, palette = 0, steps = 13 }
local FLAME_FX = new.effect { sprite = asset.sprite("flame"), anim = 0, palette = 0, steps = 12 }
local HEAT_BLAST_FX = new.effect { sprite = asset.sprite("heat-blast"), anim = 0, palette = 0, steps = 24 }
local RATTON_FX = new.effect { sprite = asset.sprite("ratton"), anim = 1, palette = 1, steps = 12 }
local SPICE_FX = new.effect { sprite = asset.sprite("spice"), anim = 0, palette = 0, steps = 14 }
local BUBBLE_SPLASH_FX = new.effect { sprite = asset.sprite("bubble-splash"), anim = 0, palette = 0, steps = 26 }
local GROUND_CRACK_FX = new.effect { sprite = asset.sprite("ground-crack"), anim = 0, palette = 0, steps = 22 }
local IMPACT_FX = new.effect { sprite = asset.sprite("impact"), anim = 0, palette = 0, steps = 14 }
local SLASH_FX = new.effect { sprite = asset.sprite("sword-slash"), anim = 0, palette = 0, steps = 12 }
local HEAL_FX = new.effect { sprite = asset.sprite("heal"), anim = 0, palette = 0, steps = 16 }
local FLASH_FX = new.effect { sprite = asset.sprite("pink-flash"), anim = 1, palette = 0, steps = 10 }
local CONFUSE_FX = new.effect { sprite = asset.sprite("confusion"), anim = 0, palette = 0, steps = 16 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 12 }

local APPEAR_SOUND = asset.sound("appear")
local ARRIVE_SOUND = asset.sound("arrive")
local BLAST_SOUND = asset.sound("hit-bomb")
local CANNON_SOUND = asset.sound("cannon")
local CRACK_SOUND = asset.sound("panel-crack")
local SHOT_SOUND = asset.sound("buster-shot")
local SPREADER_SOUND = asset.sound("spreader")
local FLAMETHROWER_SOUND = asset.sound("flamethrower")
local WIND_SOUND = asset.sound("nrthwind")
local FANFARE_SOUND = asset.sound("fanfare")
local DISCORD_SOUND = asset.sound("discord")
local TIMPANI_SOUND = asset.sound("timpani")
local METEOR_FALL_SOUND = asset.sound("meteor-fall")
local SWING_SOUND = asset.sound("sword-swing")
local THROW_SOUND = asset.sound("minibomb-throw")
local FREEZE_SOUND = asset.sound("freeze")
local RECOVER_SOUND = asset.sound("sfx-recover")
local CONFUSE_SOUND = asset.sound("confusion")
local SHIELD_SOUND = asset.sound("shield")
local GUARD_SOUND = asset.sound("guard")
local BONUS_SOUND = asset.sound("damage-bonus")
local GRAB_COUNT_SOUND = asset.sound("program-advance-part") -- A6BE 0xE3
local GRAB_FALL_SOUND = asset.sound("grab-shot-fall") -- A6BE 0x78
local GRAB_LAND_SOUND = asset.sound("grab-shot-land") -- A6BE 0x79
local FLASHMAN_SOUND = asset.sound("flashman-flash") -- A6BE 0xC5
local LAVACAN_CHARGE_SOUND = asset.sound("lavacan-charge") -- A6BE 0x115
local ICEBALL_LAND_SOUND = asset.sound("iceball-land") -- A6BE 0x124
local LAVABALL_LAND_SOUND = asset.sound("lavaball-land") -- A6BE 0x114
local SPICE_BLOOM_SOUND = asset.sound("spice-bloom") -- A6BE 0x10D
local CRSSHLD_BITE_SOUND = asset.sound("crsshld-bite") -- A6BE 0x111
local GEYSER_ERUPT_SOUND = asset.sound("checkmate") -- A6BE 0xB2
local DASH_SOUND = asset.sound("dash") -- A6BE 0xB4
local BURST_SOUND = asset.sound("burst") -- A6BE 0x94
local FLAME_SOUND = asset.sound("damage") -- A6BE 0x80
local ZAPRING_SOUND = asset.sound("zapring") -- A6BE 0xB0
local SNAKE_SOUND = asset.sound("snake") -- A6BE 0xD2
local CRACK_SHOT_SOUND = asset.sound("crack-shot") -- A6BE 0x7E
local SHOCKWAVE_SOUND = asset.sound("shockwave") -- A6BE 0x7A

local INSTRUMENT_SPRITE = asset.sprite("instrument")
local METEOR_ROCK_SPRITE = asset.sprite("meteor-rock")
local METEOR_SPRITE = asset.sprite("meteor")
local TOTEM_SPRITE = asset.sprite("totem-obj")
local FLAME_SPRITE = asset.sprite("flame")
local NEEDLER_SPRITE = asset.sprite("needler")
local TEAM_SPRITE = asset.sprite("team-ally")
local TEAM_SHOT_SPRITE = asset.sprite("team-shot")
local GRAB_SHOT_SPRITE = asset.sprite("grab-shot")
local LAVACAN_SPRITE = asset.sprite("lavacan")
local CANNBALL_SPRITE = asset.sprite("cannball")
local AIR_GUST_SPRITE = asset.sprite("air-gust")
local TORNADO_SPRITE = asset.sprite("tornado")
local SHIELD_SPRITE = asset.sprite("reflector-shield")
local YOYO_SPRITE = asset.sprite("yoyo")
local GEYSER_SPRITE = asset.sprite("geyser-obj")
local SHAKE_MOLE_SPRITE = asset.sprite("shake-mole")
local CONDOR_LOOK = attachment.look { sprite = asset.sprite("boomer"), palette = 1 } -- A6BE 0c-1e pal 1
local FIRE_PILLAR_SPRITE = asset.sprite("fire-pillar")
local RATTON_SPRITE = asset.sprite("ratton")
local ROCKARM_SPRITE = asset.sprite("rockarm-obj")
local SHOCKWAVE_SPRITE = asset.sprite("shockwave")
local GRAB_MARK_FX = new.effect { sprite = GRAB_SHOT_SPRITE, anim = 1, palette = 0, steps = 16 }

local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x0F880080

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
--    + SFX `0xE3`), then drops `stolen` sequential falling `0c-0e` strikes (24t apart, 40/80 dmg each)
--    onto every opponent actor!
-- =============================================================================
type GrabDropState = { elapsed: number, hit_mod: number }

local GRAB_DROP_KIND = new.kind {
    id = "utility/grab-drop",
    pool = "attack",
    state = { elapsed = "u8", hit_mod = "u8" },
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
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0xA0_0000)
            ;(me.state :: GrabDropState).elapsed = 0
            battle.play_sound(GRAB_FALL_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GrabDropState
            s.elapsed += 1
            local p = me.pos
            local nz = math.max(0, int.i32(p.z - 0x0A_0000))
            me.pos = Vec3.new(p.x, p.y, nz)
            if s.elapsed >= 16 then
                dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.impact,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = s.hit_mod,
                })
                battle.effect(Vec3.new(p.x, p.y, 0x10_0000), IMPACT_FX)
                battle.play_sound(GRAB_LAND_SOUND)
                battle.shake_camera(1, 8)
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type GrabRevState = { stolen: number, dropped: number }

local GRAB_REVENGE_CTRL = new.kind {
    id = "utility/grab-revenge-controller",
    pool = "effect",
    state = { stolen = "u8", dropped = "u8" },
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
                            battle.effect(Vec3.new(cx, cy, 0x08_0000), GRAB_MARK_FX)
                        end
                    end
                end
                s.stolen = stolen
                s.dropped = 0
                me.timer = 0
                if stolen > 0 then
                    battle.play_sound(GRAB_COUNT_SOUND)
                else
                    battle.play_sound(APPEAR_SOUND)
                end
                me.phase_init = 4
            end
            if s.stolen == 0 then
                me.timer += 1
                if me.timer >= 18 then
                    dimming_chips.done(me)
                end
                return
            end
            if me.timer >= 12 and (me.timer - 12) % 24 == 0 and s.dropped < s.stolen then
                s.dropped += 1
                local is_last = s.dropped == s.stolen
                local opp_side = bit32.bxor(me.alliance, 1)
                for _, opp in battle.alive_actors(opp_side) do
                    if not opp:status("dead") then
                        local d = battle.spawn(GRAB_DROP_KIND)
                        if d then
                            d.panel_x, d.panel_y = opp.panel_x, opp.panel_y
                            d.alliance, d.flip = me.alliance, me.flip
                            d.run_while_dimmed = true
                            d:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            ;(d.state :: GrabDropState).hit_mod = if is_last then 3 else 1
                        end
                    end
                end
            end
            me.timer += 1
            if s.dropped >= s.stolen and me.timer >= 12 + (s.stolen - 1) * 24 + 22 then
                dimming_chips.done(me)
            end
        end,
    },
}

-- =============================================================================
-- 2. NrthWind (0x0B1): Dimming 15 (0x080F974C) -> AtkObj 0x2C (0x080DB404).
--    Strips ALL barriers & auras from both sides via field-wide Wind hitbox (`collision.wind_strip`)
--    with ROM SFX `nrthwind` (0xEF) and wind gust particles!
-- =============================================================================
local NRTHWIND_CTRL = new.kind {
    id = "utility/nrthwind-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "NrthWind",
        effect = function(me: Object)
            if me.phase_init == 0 then
                dim_hitbox(me, {
                    panel_x = 3,
                    panel_y = 2,
                    element = WIND_ELEM,
                    z = 0x10_0000,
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
                            battle.effect(actor.pos, WIND_FX)
                        end
                    end
                end
                battle.region_effects(3, 2, regions.field, me.alliance, WIND_FX, 0x10_0000)
                battle.play_sound(WIND_SOUND)
                me.timer = 48
                me.phase_init = 4
            end
            if me.timer > 0 and me.timer % 8 == 0 then
                battle.region_effects(3, 2, regions.field, me.alliance, WIND_FX, 0x10_0000)
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t < 0 then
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
--    ALWAYS flashes screen + SFX `0xC5` (`flashman-flash`).
--    **ONLY if user is currently Confused** does it fire field-wide Confuse pulse; otherwise whiffs!
-- =============================================================================
local PANIC_ACTION = new.action {
    id = "panic/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ActTimer)
        if me.step_init == 0 then
            me:set_animation(anims.idle(me))
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 2 then
            battle.palette_flash(1, 16, true, true)
            battle.play_sound(FLASHMAN_SOUND)
            if me:status("confused") then
                hitbox.spawn(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.field,
                    hit_effect = sparks.plain,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = 0,
                    hit_mod = 0,
                    status = statuses.confuse,
                })
            end
        elseif s.timer >= 16 then
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 5. Meteor Rocks: RndmMetr (0x057), HoleMetr (0x058), ShotMetr (0x059).
--    ROM Dimming 0x2D (0x080FB844) -> AtkObj 0x30 (0x080DB9FE, `0c-0f`, HP 40/60/80, class 1):
--    Places destructible Meteor Rock in front; in live battle drops falling Fire meteors
--    (`10-0a`, SFX `0xE1`/`0x76`, NO panel breaking on any of the 3 including HoleMetr!):
--      - RndmMetr: 12 meteors every 30t on random enemy panels (weighted toward enemy).
--      - HoleMetr: 15 meteors every 20t sweeping enemy panels column-by-column.
--      - ShotMetr:  9 meteors every 20t at mirrored column (cycling rows 1..3).
-- =============================================================================
type MeteorFallState = { ticks: number }

local METEOR_FALL_KIND = new.kind {
    id = "utility/meteor-fall",
    pool = "attack",
    state = { ticks = "u8" },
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
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0xA0_0000)
            ;(me.state :: MeteorFallState).ticks = 16
            battle.play_sound(METEOR_FALL_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: MeteorFallState
            field.highlight(me.panel_x, me.panel_y)
            local p = me.pos
            me.pos = Vec3.new(p.x, p.y, math.max(0, int.i32(p.z - 0x0A_0000)))
            s.ticks -= 1
            if s.ticks <= 0 then
                -- ROM 0x080D6D98: r7[5] == 0 -> NEVER cracks or breaks panels!
                battle.hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 1, -- fire
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.blast,
                    target = collision.hits_navis,
                    self_type = collision.thrown,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                local cx, cy = field.center(me.panel_x, me.panel_y)
                battle.effect(Vec3.new(cx, cy, 0x10_0000), METEOR_FX)
                battle.play_sound(BLAST_SOUND)
                battle.shake_camera(1, 6)
                me:set_lifecycle("destroy")
                return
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
}

local function meteor_rock_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    battle.effect(me.pos, PUFF_FX)
    if me.hp == 0 then
        battle.play_sound(BLAST_SOUND)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local function pick_meteor_target(me: Object, s: MeteorRockState): (number, number)
    local opp_side = bit32.bxor(me.alliance, 1)
    if s.mode == 1 then
        -- RndmMetr: weighted toward enemy panel when rng % 16 < 10.
        if battle.rng_positive() % 16 < 10 then
            return enemy_pos(me.alliance)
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
        if #candidates > 0 then
            local pick = candidates[battle.rng_positive() % #candidates + 1]
            return bit32.band(pick, 7), bit32.rshift(pick, 4)
        end
        return enemy_pos(me.alliance)
    elseif s.mode == 2 then
        -- HoleMetr: sequential column-by-column sweep across enemy alliance panels.
        local list: { number } = {}
        local start_x, end_x, step_x = if me.alliance == 0 then 1 else 6, if me.alliance == 0 then 6 else 1, if me.alliance == 0 then 1 else -1
        for x = start_x, end_x, step_x do
            for y = 1, 3 do
                local p = field.panel(x, y)
                if p and p.alliance == opp_side and p.kind ~= "missing" then
                    table.insert(list, bit32.bor(x, bit32.lshift(y, 4)))
                end
            end
        end
        if #list > 0 then
            local packed = list[(s.step % #list) + 1]
            return bit32.band(packed, 0x0F), bit32.rshift(packed, 4)
        end
        return enemy_pos(me.alliance)
    else
        -- ShotMetr: mirrored column relative to user (cycling y = 1, 2, 3).
        local user = battle.player(me.alliance)
        local ux = if user then user.panel_x else (me.panel_x - me.facing)
        local tx = math.clamp(2 * me.panel_x - ux, 1, 6)
        local ty = (s.step % 3) + 1
        return tx, ty
    end
end

local METEOR_ROCK_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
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
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        local s = me.state :: MeteorRockState
        if s.cd > 1 then
            s.cd -= 1
            return
        end
        if s.remaining == 0 then
            me:set_action(2)
            return
        end
        local tx, ty = pick_meteor_target(me, s)
        local m = battle.spawn(METEOR_FALL_KIND)
        if m then
            m.panel_x, m.panel_y = tx, ty
            m.alliance, m.flip = me.alliance, me.flip
            m.element = 1
            m:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
        end
        s.step += 1
        s.remaining -= 1
        s.cd = METEOR_INTERVAL[s.mode] or 20
    end,
}

local METEOR_ROCK_KIND = new.kind {
    id = "utility/meteor-rock",
    pool = "attack",
    state = { mode = "u8", remaining = "u8", cd = "u8", step = "u8" },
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
            sprite.shadow = "with_sprite"
            sprite.palette = math.max(0, s.mode - 1)
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = hp, hp
            me.timer = 6000
            s.remaining = METEOR_COUNT[s.mode] or 12
            s.cd = 15
            s.step = 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            battle.play_sound(APPEAR_SOUND)
            battle.effect(me.pos, PUFF_FX)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me)
            me:hit_spark()
            obstacle.tick_lifetime(me)
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = METEOR_ROCK_ACTIONS[a]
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
                local user = me.related1
                if user then
                    local tx = user.panel_x + user.facing
                    local ty = user.panel_y
                    if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                        local o = battle.spawn(METEOR_ROCK_KIND)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance, o.flip = user.alliance, user.flip
                            o.element = 1
                            o:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            ;(o.state :: MeteorRockState).mode = s.mode
                            obstacle.register(o, user.alliance, 1)
                        end
                    else
                        battle.effect(user.pos, PUFF_FX)
                    end
                end
                me.timer = 18
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t < 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function meteor_hook(mode: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(METEOR_CTRL, user, spec)
        if o then
            local st = o.state :: MeteorState
            st.mode = mode
        end
        return o
    end
end

-- =============================================================================
-- 6. LavaCan1-3 (0x007..0x009), Volcano (0x072), IceBall (0x019), LavaBall (0x01A)
--    - LavaCan1-3 & Volcano (Fam 0x34 `0x080B3FAC`): counts own-side `"lava"` panels,
--      reverts them to `"normal"`, adds +10 dmg per panel & upgrades shot to piercing!
--      Fires fast straight shot (`0c-33` pal 0..3); Volcano fires 3 rows (`y, y-1, y+1`)!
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

type LavaShotState = { piercing: boolean }

local LAVACAN_SHOT_KIND = new.kind {
    id = "utility/lavacan-shot",
    pool = "attack",
    state = { piercing = "bool" },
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
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            local self_type = if s.piercing then collision.piercing else collision.attack
            me:setup_collision(self_type, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.fire)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: LavaShotState
            if c.hit_flags ~= 0 and not s.piercing then
                c:set_region(nil)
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
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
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
                if s.absorbed > 0 then
                    battle.play_sound(LAVACAN_CHARGE_SOUND)
                end
                me.step_init = 4
                return
            end
            s.timer += 1
            local fire_tick = if s.absorbed > 0 then 18 else 10
            if s.timer == fire_tick then
                me:set_animation(anims.LAVACAN_FIRE)
                local base_dmg = me.attack_damage + me.extra + s.absorbed * 10
                local dmg_word = int.u32(base_dmg + me.hit_param * 0x10000)
                local boosted = s.absorbed > 0
                battle.play_sound(if boosted then BONUS_SOUND else CANNON_SOUND)
                local sx = me.panel_x + me.facing
                local rows = if three_rows then { 1, 2, 3 } else { me.panel_y }
                for _, ry in rows do
                    if field.valid(sx, ry) then
                        local shot = battle.spawn(LAVACAN_SHOT_KIND)
                        if shot then
                            shot.panel_x, shot.panel_y = sx, ry
                            shot.alliance, shot.flip = me.alliance, me.flip
                            shot.element = 1 -- fire
                            shot:set_damage_word(dmg_word)
                            ;(shot.state :: LavaShotState).piercing = boosted
                        end
                    end
                end
            elseif s.timer >= fire_tick + 14 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

local VOLCANO_ACTION = make_lavacan_action("volcano/action", 4, true)

type ElemBallState = {
    start_x: number,
    start_y: number,
    land_px: number,
    land_py: number,
    elapsed: number,
    duration: number,
    is_ice: boolean,
}

local ELEM_BALL_KIND = new.kind {
    id = "utility/elem-ball",
    pool = "attack",
    state = {
        start_x = "i32",
        start_y = "i32",
        land_px = "u8",
        land_py = "u8",
        elapsed = "u8",
        duration = "u8",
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
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            local sx, sy = field.center(me.panel_x, me.panel_y)
            s.start_x, s.start_y = sx, sy
            s.elapsed = 0
            s.duration = 28
            me.pos = Vec3.new(sx, sy, 0x30_0000)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: ElemBallState
            s.elapsed += 1
            local lx, ly = s.land_px, s.land_py
            local end_x, end_y = field.center(lx, ly)
            local frac = math.min(1, s.elapsed / s.duration)
            local px = int.i32(s.start_x + math.floor((end_x - s.start_x) * frac))
            local py = int.i32(s.start_y + math.floor((end_y - s.start_y) * frac))
            local arc_z = int.i32(math.floor((1 - frac) * 0x30_0000 + 4 * frac * (1 - frac) * 0x38_0000))
            me.pos = Vec3.new(px, py, arc_z)
            if s.elapsed >= s.duration then
                if field.valid(lx, ly) and field.solid(lx, ly) then
                    -- ROM 0x080D6562 / 0x080D658A: IceBall does NOT directly inflict Freeze status!
                    battle.hitbox(me, {
                        panel_x = lx,
                        panel_y = ly,
                        element = if s.is_ice then 2 else 1,
                        z = 0x10_0000,
                        region = regions.single,
                        hit_effect = if s.is_ice then sparks.aqua else sparks.fire,
                        target = collision.hits_navis,
                        self_type = collision.thrown_break,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    field.set_type(lx, ly, if s.is_ice then "ice" else "lava")
                    battle.effect(Vec3.new(end_x, end_y, 0x10_0000), if s.is_ice then ICE_FX else METEOR_FX)
                    battle.play_sound(if s.is_ice then ICEBALL_LAND_SOUND else LAVABALL_LAND_SOUND)
                elseif field.valid(lx, ly) then
                    battle.effect(Vec3.new(end_x, end_y, 0), PUFF_FX)
                end
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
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
                local b = battle.spawn(ELEM_BALL_KIND)
                if b then
                    b.panel_x, b.panel_y = me.panel_x, me.panel_y
                    b.alliance, b.flip = me.alliance, me.flip
                    b.element = if is_ice then 2 else 1
                    b:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    local bs = b.state :: ElemBallState
                    bs.land_px = math.clamp(me.panel_x + me.facing * 3, 1, 6)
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
-- 7. AirStrm1-3 (0x032..0x034): A6BE Fam 0x31 (`0x080B3CB4`):
--    Two-phase attack: Phase 1 (100/80/60f) emits Wind suction gusts (`10-0f`, SFX `0xEF`)
--    cycling rows 3,2,1; Phase 2 launches 3 multi-hit Tornadoes (`0c-1a`) across all 3 rows!
-- =============================================================================
local AIRSTRM_GUST_KIND = new.kind {
    id = "utility/airstrm-gust",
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
            sprite:load(AIR_GUST_SPRITE)
            sprite.shadow = "hidden"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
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
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                -- Pull opponent 1 panel toward user (suction!).
                local opp_side = bit32.bxor(me.alliance, 1)
                for _, opp in battle.alive_actors(opp_side) do
                    if opp.panel_x == me.panel_x and opp.panel_y == me.panel_y and not opp:status("dead") and not opp:status("super_armor") then
                        local nx = opp.panel_x - me.facing
                        if field.valid(nx, opp.panel_y) then
                            local p = field.panel(nx, opp.panel_y)
                            if p and p.alliance == opp.alliance and field.check(nx, opp.panel_y, SOLID_PANEL, OCCUPIED_PANEL) and opp:can_move() then
                                opp.panel_x = nx
                                opp:set_coordinates_from_panel()
                                opp:update_collision_panels()
                            end
                        end
                    end
                end
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0A_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type AirTornadoState = { tick: number, step_ticks: number }

local AIRSTRM_TORNADO_KIND = new.kind {
    id = "utility/airstrm-tornado",
    pool = "attack",
    state = { tick = "u8", step_ticks = "u8" },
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
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            ;(me.state :: AirTornadoState).tick = 0
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: AirTornadoState
            if s.tick == 0 then
                battle.hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = WIND_ELEM,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.plain,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 1,
                })
            end
            s.tick += 1
            if s.tick >= 6 then
                s.tick = 0
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) then
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type AirStrmState = { timer: number, phase: number, gust_row: number, rows: { number }, fired: number }

local function make_airstrm_action(id: string, phase1_dur: number): Action
    return new.action {
        id = id,
        state = { timer = "u16", phase = "u8", gust_row = "u8", rows = "u8[3]", fired = "u8" },
        update = function(me: Object, s: AirStrmState)
            if me.step_init == 0 then
                me:set_animation(anims.FLAMETHROWER)
                me:open_counter_window()
                me:set_status("using_action", true)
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
                -- Phase 1: suction wind gusts every 12t cycling rows 3,2,1.
                if s.timer % 12 == 1 then
                    local sx = me.panel_x + me.facing
                    if field.valid(sx, s.gust_row) then
                        local g = battle.spawn(AIRSTRM_GUST_KIND)
                        if g then
                            g.panel_x, g.panel_y = sx, s.gust_row
                            g.alliance, g.flip = me.alliance, me.flip
                            g.element = WIND_ELEM
                            g:set_damage_word(0)
                        end
                    end
                    battle.play_sound(WIND_SOUND)
                    s.gust_row = if s.gust_row <= 1 then 3 else (s.gust_row - 1)
                end
                if s.timer >= phase1_dur then
                    s.phase = 1
                    s.timer = 0
                end
            else
                -- Phase 2: 3 Tornadoes across all 3 rows in shuffled order (10t apart)!
                if s.fired < 3 and (s.timer == 8 or s.timer == 18 or s.timer == 28) then
                    s.fired += 1
                    local row = s.rows[s.fired]
                    local sx = me.panel_x + me.facing
                    if field.valid(sx, row) then
                        local t = battle.spawn(AIRSTRM_TORNADO_KIND)
                        if t then
                            t.panel_x, t.panel_y = sx, row
                            t.alliance, t.flip = me.alliance, me.flip
                            t.element = WIND_ELEM
                            t:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        end
                    end
                    battle.play_sound(WIND_SOUND)
                end
                if s.timer >= 36 then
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
type TotemFlameState = { tick: number }

local TOTEM_FLAME_KIND = new.kind {
    id = "utility/totem-flame",
    pool = "attack",
    state = { tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(FLAME_SPRITE)
            sprite.shadow = "hidden"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            ;(me.state :: TotemFlameState).tick = 0
            battle.play_sound(FLAMETHROWER_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: TotemFlameState
            if s.tick == 0 then
                battle.hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 1, -- fire
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.fire,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.effect(me.pos, FLAME_FX)
            end
            s.tick += 1
            if s.tick >= 6 then
                s.tick = 0
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) then
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type TotemState = { tier: number, cycles_left: number, step: number, wait: number }

local function totem_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    battle.effect(me.pos, PUFF_FX)
    if me.hp == 0 then
        battle.play_sound(BLAST_SOUND)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local TOTEM_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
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
        local s = me.state :: TotemState
        if s.wait > 1 then
            s.wait -= 1
            return
        end
        if s.step == 0 then
            -- Fire flame wave down the row!
            local fx = me.panel_x + me.facing
            if field.valid(fx, me.panel_y) then
                local f = battle.spawn(TOTEM_FLAME_KIND)
                if f then
                    f.panel_x, f.panel_y = fx, me.panel_y
                    f.alliance, f.flip = me.alliance, me.flip
                    f.element = 1
                    f:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                end
            end
            s.step = 1
            s.wait = 40
        elseif s.step == 1 then
            -- Heal owner 120 HP (ROM 0x78 at 0x080E8D52; hooks AntiRecv!).
            local owner = battle.player(me.alliance)
            if owner and not owner:status("dead") then
                owner:heal(120, true)
            end
            s.cycles_left -= 1
            if s.cycles_left == 0 then
                s.step = 2
                s.wait = 30
            else
                s.step = 0
                s.wait = 100
            end
        else
            me:set_action(2)
        end
    end,
}

local TOTEM_KIND = new.kind {
    id = "utility/totem",
    pool = "attack",
    state = { tier = "u8", cycles_left = "u8", step = "u8", wait = "u8" },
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
            sprite.shadow = "with_sprite"
            sprite.palette = math.max(0, s.tier - 1)
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 50, 50
            me.timer = 6000
            s.cycles_left = s.tier
            s.step = 0
            s.wait = 30
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            battle.play_sound(APPEAR_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me)
            me:hit_spark()
            obstacle.tick_lifetime(me)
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
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.buster_shoot(me))
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
            end
            if s.timer == 6 then
                local tx = me.panel_x + me.facing
                local ty = me.panel_y
                if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                    local o = battle.spawn(TOTEM_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = 1
                        local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                        o:set_damage_word(damage)
                        ;(o.state :: TotemState).tier = tier
                        obstacle.register(o, me.alliance, 1)
                    end
                else
                    battle.effect(me.pos, PUFF_FX)
                end
            end
            s.timer += 1
            if s.timer >= 18 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 9. Spice1-3 (0x048..0x04A): Non-dimming column-by-column sweep exploding Grass panels!
-- Verified against A6BE Family 43 (0x080B3972, b11=0x01) -> AttackObj 0x46 (0x080DE6BC):
-- non-dimming action sweeping all 6 columns every 8 ticks.
-- =============================================================================
type SpiceSweepState = { col: number, tick: number }

local SPICE_SWEEP_KIND = new.kind {
    id = "utility/spice-sweep",
    pool = "attack",
    state = { col = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: SpiceSweepState
            s.col = if me.alliance == 0 then 1 else 6
            s.tick = 0
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: SpiceSweepState
            if s.tick == 0 then
                local hit_any = false
                for py = 1, 3 do
                    local p = field.panel(s.col, py)
                    if p and p.kind == "grass" then
                        hit_any = true
                        battle.hitbox(me, {
                            panel_x = s.col,
                            panel_y = py,
                            element = 4, -- wood
                            z = 0x10_0000,
                            region = regions.single,
                            hit_effect = sparks.wood,
                            target = collision.hits_navis,
                            self_type = collision.piercing,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        local cx, cy = field.center(s.col, py)
                        battle.effect(Vec3.new(cx, cy, 0x10_0000), SPICE_FX)
                    end
                end
                if hit_any then
                    battle.play_sound(SPICE_BLOOM_SOUND)
                end
            end
            s.tick += 1
            if s.tick >= 8 then
                s.tick = 0
                local next_col = s.col + me.facing
                if next_col < 1 or next_col > 6 then
                    me:set_lifecycle("destroy")
                    return
                end
                s.col = next_col
            end
        else
            me:destroy()
        end
    end,
}

local function make_spice_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.idle(me))
                me:set_status("using_action", true)
                local o = battle.spawn(SPICE_SWEEP_KIND)
                if o then
                    o.panel_x, o.panel_y = me.panel_x, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    o:set_damage_word(damage)
                end
                s.timer = 0
                me.step_init = 4
            end
            s.timer += 1
            if s.timer >= 14 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 10. CrsShld1-3 (0x068..0x06A): A6BE Fam 0x05 sub 3..5 (`0x080B12D4`) -> Atk 0x44 (`0x080DE380`):
--     26-tick guard stance (`0c-03` anim 6 pal 0/1/2, SFX `0x8C`); on blocking an attack,
--     launches straight-line `0c-03` anim 9 cross projectile (12 px/f, single panel Null, SFX `0x111`)!
-- =============================================================================
local CRSSHLD_LOOKS = {
    attachment.look { sprite = SHIELD_SPRITE, palette = 0 },
    attachment.look { sprite = SHIELD_SPRITE, palette = 1 },
    attachment.look { sprite = SHIELD_SPRITE, palette = 2 },
}

type CrsProjState = { pal: number }

local CRSSHLD_PROJ_KIND = new.kind {
    id = "utility/crsshld-bite",
    pool = "attack",
    state = { pal = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: CrsProjState
            me.visible = true
            local sprite = me.sprite
            sprite:load(SHIELD_SPRITE)
            sprite.shadow = "hidden"
            sprite.palette = s.pal
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 9, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(CRSSHLD_BITE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0C_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type CrsState = { timer: number, countered: boolean }

local function make_crsshld_action(id: string, pal_idx: number): Action
    return new.action {
        id = id,
        state = { timer = "u16", countered = "bool" },
        update = function(me: Object, s: CrsState)
            if me.step_init == 0 then
                me:set_animation(anims.idle(me))
                me:set_status("guard", true)
                me:set_status("using_action", true)
                attachment.attach(me, CRSSHLD_LOOKS[pal_idx] or CRSSHLD_LOOKS[1], "related", 6)
                s.timer = 0
                s.countered = false
                battle.play_sound(SHIELD_SOUND)
                me.step_init = 4
                return
            end
            if not s.countered and me.collision.guard_dirs ~= 0 then
                s.countered = true
                battle.play_sound(GUARD_SOUND)
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local proj = battle.spawn(CRSSHLD_PROJ_KIND)
                    if proj then
                        proj.panel_x, proj.panel_y = sx, me.panel_y
                        proj.alliance, proj.flip = me.alliance, me.flip
                        proj.element = 0
                        proj:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(proj.state :: CrsProjState).pal = pal_idx - 1
                    end
                end
            end
            s.timer += 1
            if s.timer >= 26 then
                me:set_status("guard", false)
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 11. Geyser (0x06B), Shake1-3 (0x06E..0x070), Condor (0x073),
--     Burning (0x074), FireRatn (0x075), RockArm1-3 (0x091..0x093)
-- =============================================================================

-- 11a. Geyser (0x06B): Throws `0c-21` to `(x+3*dir, y)`.
--      **ONLY erupts if landing panel is a HOLE (non-solid!)**; fizzles in puff on solid panel!
type GeyserState = {
    start_x: number,
    start_y: number,
    land_px: number,
    land_py: number,
    stage: number, -- 0=flight, 1=erupt
    tick: number,
}

local GEYSER_KIND = new.kind {
    id = "utility/geyser",
    pool = "attack",
    state = { start_x = "i32", start_y = "i32", land_px = "u8", land_py = "u8", stage = "u8", tick = "u8" },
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
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            local sx, sy = field.center(me.panel_x, me.panel_y)
            s.start_x, s.start_y = sx, sy
            s.stage = 0
            s.tick = 0
            me.pos = Vec3.new(sx, sy, 0x30_0000)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GeyserState
            s.tick += 1
            if s.stage == 0 then
                local lx, ly = s.land_px, s.land_py
                local end_x, end_y = field.center(lx, ly)
                local frac = math.min(1, s.tick / 24)
                local px = int.i32(s.start_x + math.floor((end_x - s.start_x) * frac))
                local py = int.i32(s.start_y + math.floor((end_y - s.start_y) * frac))
                local arc_z = int.i32(math.floor((1 - frac) * 0x30_0000 + 4 * frac * (1 - frac) * 0x38_0000))
                me.pos = Vec3.new(px, py, arc_z)
                if s.tick >= 24 then
                    -- ROM 0x080DB8F8: MUST land on a non-solid Hole panel! If solid -> FIZZLE!
                    if field.valid(lx, ly) and not field.solid(lx, ly) then
                        s.stage = 1
                        s.tick = 0
                        me.panel_x, me.panel_y = lx, ly
                        me.pos = Vec3.new(end_x, end_y, 0)
                        local sprite = me.sprite
                        sprite:load(GEYSER_SPRITE)
                        sprite.shadow = "hidden"
                        me.anim, me.anim_loaded = 0, 0xFF
                        battle.play_sound(GEYSER_ERUPT_SOUND)
                        battle.shake_camera(2, 18)
                        hitbox.spawn(me, {
                            panel_x = lx,
                            panel_y = ly,
                            element = 2, -- aqua
                            z = 0x10_0000,
                            region = regions.square,
                            hit_effect = sparks.aqua,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        battle.region_effects(lx, ly, regions.square, me.alliance, BUBBLE_SPLASH_FX, 0x10_0000)
                    else
                        battle.effect(Vec3.new(end_x, end_y, 0), PUFF_FX)
                        me:set_lifecycle("destroy")
                        return
                    end
                end
            else
                if s.tick == 15 then
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 2, -- aqua
                        z = 0x10_0000,
                        region = regions.square,
                        hit_effect = sparks.aqua,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                elseif s.tick >= 30 then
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
            local g = battle.spawn(GEYSER_KIND)
            if g then
                g.panel_x, g.panel_y = me.panel_x, me.panel_y
                g.alliance, g.flip = me.alliance, me.flip
                g.element = 2
                g:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                local gs = g.state :: GeyserState
                gs.land_px = math.clamp(me.panel_x + me.facing * 3, 1, 6)
                gs.land_py = me.panel_y
            end
        elseif s.timer >= 22 then
            me:exit_attack()
        end
    end,
}

-- 11b. Shake1-3 (0x06E..0x070): Throws to `(x+3*dir, y)` -> places Shake/Mole field object (`04-19` pal 0/1/2)
--      that pops up periodically attacking `regions.region_1d`; single fallback hit if landing blocked!
type ShakeMoleState = { pal: number, tick: number, pops_left: number }

local SHAKE_MOLE_KIND = new.kind {
    id = "utility/shake-mole",
    pool = "attack",
    state = { pal = "u8", tick = "u8", pops_left = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: ShakeMoleState
            me.visible = true
            local sprite = me.sprite
            sprite:load(SHAKE_MOLE_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = s.pal
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.tick = 0
            s.pops_left = 3
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: ShakeMoleState
            if s.tick == 12 or s.tick == 52 or s.tick == 92 then
                if s.pops_left > 0 then
                    s.pops_left -= 1
                    me.anim, me.anim_loaded = 1, 0xFF
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0x10_0000,
                        region = regions.region_1d,
                        hit_effect = sparks.impact,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.region_effects(me.panel_x, me.panel_y, regions.region_1d, me.alliance, GROUND_CRACK_FX, 0x10_0000)
                    battle.play_sound(BLAST_SOUND)
                    battle.shake_camera(2, 10)
                end
            end
            s.tick += 1
            if s.tick >= 120 then
                battle.effect(me.pos, PUFF_FX)
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type ShakeThrowState = {
    start_x: number,
    start_y: number,
    land_px: number,
    land_py: number,
    elapsed: number,
    pal: number,
}

local SHAKE_THROW_KIND = new.kind {
    id = "utility/shake-throw",
    pool = "attack",
    state = { start_x = "i32", start_y = "i32", land_px = "u8", land_py = "u8", elapsed = "u8", pal = "u8" },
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
            sprite:load(SHAKE_MOLE_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = s.pal
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            local sx, sy = field.center(me.panel_x, me.panel_y)
            s.start_x, s.start_y = sx, sy
            s.elapsed = 0
            me.pos = Vec3.new(sx, sy, 0x30_0000)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: ShakeThrowState
            s.elapsed += 1
            local lx, ly = s.land_px, s.land_py
            local end_x, end_y = field.center(lx, ly)
            local frac = math.min(1, s.elapsed / 20)
            local px = int.i32(s.start_x + math.floor((end_x - s.start_x) * frac))
            local py = int.i32(s.start_y + math.floor((end_y - s.start_y) * frac))
            local arc_z = int.i32(math.floor((1 - frac) * 0x30_0000 + 4 * frac * (1 - frac) * 0x30_0000))
            me.pos = Vec3.new(px, py, arc_z)
            if s.elapsed >= 20 then
                if field.valid(lx, ly) and field.check(lx, ly, SOLID_PANEL, OCCUPIED_PANEL) then
                    -- Place Shake/Mole object on valid solid unoccupied panel!
                    local mole = battle.spawn(SHAKE_MOLE_KIND)
                    if mole then
                        mole.panel_x, mole.panel_y = lx, ly
                        mole.alliance, mole.flip = me.alliance, me.flip
                        mole:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        ;(mole.state :: ShakeMoleState).pal = s.pal
                    end
                elseif field.valid(lx, ly) then
                    -- Fallback direct landing hit if panel is occupied or hole.
                    battle.hitbox(me, {
                        panel_x = lx,
                        panel_y = ly,
                        element = 0,
                        z = 0x10_0000,
                        region = regions.single,
                        hit_effect = sparks.impact,
                        target = collision.hits_navis,
                        self_type = collision.thrown,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.effect(Vec3.new(end_x, end_y, 0x10_0000), GROUND_CRACK_FX)
                    battle.play_sound(BLAST_SOUND)
                end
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
                local o = battle.spawn(SHAKE_THROW_KIND)
                if o then
                    o.panel_x, o.panel_y = me.panel_x, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    local st = o.state :: ShakeThrowState
                    st.land_px = math.clamp(me.panel_x + me.facing * 3, 1, 6)
                    st.land_py = me.panel_y
                    st.pal = pal
                end
            elseif s.timer >= 22 then
                me:exit_attack()
            end
        end,
    }
end

-- 11c. Condor (0x073): A6BE Fam 0x21 sub 1 (`0x080B2F62`):
--      Physical intangible dash (`0x28`->`0x29`->`0x2A`, `0c-1e` pal 1, SFX `0xB4`+`0x94`, 14 px/f)!
type CondorState = { timer: number, orig_x: number, last_x: number, stage: number }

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
            if s.timer >= 24 then
                s.stage = 1
                s.timer = 0
                me:set_animation(anims.DASH_LAUNCH)
                if me.related1 then
                    me.related1.anim = 1
                end
            end
        elseif s.stage == 1 then
            if s.timer >= 6 then
                s.stage = 2
                s.timer = 0
                me:set_animation(anims.DASH_FLY)
                if me.related1 then
                    me.related1.anim = 2
                end
                battle.play_sound(BURST_SOUND)
                if me.has_collision then
                    me.collision:set_region(nil)
                end
            end
        elseif s.stage == 2 then
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0E_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                s.stage = 3
                s.timer = 0
                me.related1 = nil
                me.panel_x = s.orig_x
                me:set_coordinates_from_panel()
                me:set_animation(anims.MOVE_ARRIVE)
                if me.has_collision then
                    me.collision:set_region(regions.single)
                    me:update_collision_panels()
                end
                return
            end
            if me.panel_x ~= s.last_x then
                s.last_x = me.panel_x
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                battle.hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.heavy,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = damage,
                    hit_mod = 3,
                })
                for _, obj in field.all_objects() do
                    if obj.active and obj.panel_x == me.panel_x and obj.panel_y == me.panel_y and obstacle.present(obj) then
                        s.stage = 3
                        s.timer = 0
                        me.related1 = nil
                        me.panel_x = s.orig_x
                        me:set_coordinates_from_panel()
                        me:set_animation(anims.MOVE_ARRIVE)
                        if me.has_collision then
                            me.collision:set_region(regions.single)
                            me:update_collision_panels()
                        end
                        return
                    end
                end
            end
        else
            if s.timer >= 8 then
                me.related1 = nil
                me:exit_attack()
            end
        end
    end,
}

-- 11d. Burning (0x074): A6BE Fam 0x24 sub 1 (`0x080B3316`):
--      2-stage `+` fire cross (`10-22`, SFX `0x80` x2) centered **1 panel ahead `(x+dir, y)`**!
type BurnPillarState = { tick: number, hit_done: boolean }

local BURN_PILLAR_KIND = new.kind {
    id = "utility/burning-pillar",
    pool = "attack",
    state = { tick = "u8", hit_done = "bool" },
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
            sprite.shadow = "hidden"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local s = me.state :: BurnPillarState
            s.tick = 0
            s.hit_done = false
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
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: BurnPillarState
            if c.hit_flags ~= 0 then
                s.hit_done = true
                c:set_region(nil)
            end
            s.tick += 1
            if s.tick >= 15 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if not s.hit_done then
                c:present()
            end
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

local BURNING_ACTION = new.action {
    id = "burning/action",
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
        local cx = me.panel_x + me.facing
        local cy = me.panel_y
        local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
        if s.timer == 6 then
            if field.valid(cx, cy) and field.solid(cx, cy) then
                spawn_burn_pillar(me, cx, cy, damage)
                battle.play_sound(FLAME_SOUND)
            end
        elseif s.timer == 16 then
            for _, off in { { 0, -1 }, { 0, 1 }, { 1, 0 }, { -1, 0 } } do
                spawn_burn_pillar(me, cx + off[1], cy + off[2], damage)
            end
            battle.play_sound(FLAME_SOUND)
        elseif s.timer >= 28 then
            me:exit_attack()
        end
    end,
}

-- 11e. FireRatn (0x075): A6BE Fam 0x1D sub 4 (`0x080B2BE4`) -> Atk 0x24 (`0x080D9F40`):
--      Places 200-HP stationary Ratton obstacle (`0c-20`) on panel ahead; sits idle until
--      **ignited by Fire damage OR standing on a Lava panel**, then charges & turns once for 230 Fire!
type FireRatnState = { ignited: boolean, turned: boolean, dir_x: number, dir_y: number }

local FIRERATN_OBJ_KIND = new.kind {
    id = "utility/fireratn-obstacle",
    pool = "attack",
    state = { ignited = "bool", turned = "bool", dir_x = "i8", dir_y = "i8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(RATTON_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = 1
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.hp, me.max_hp = 200, 200
            me.timer = 1800
            local s = me.state :: FireRatnState
            s.ignited = false
            s.turned = false
            s.dir_x = me.facing
            s.dir_y = 0
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.everything, 3)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(ZAPRING_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: FireRatnState
            if not s.ignited then
                -- Check Fire damage (`element 1`) OR standing on a Lava panel (`0x080DA054`)!
                local fire_dmg = c:element_damage(1)
                local cur_p = field.panel(me.panel_x, me.panel_y)
                if fire_dmg > 0 or (cur_p ~= nil and cur_p.kind == "lava") then
                    s.ignited = true
                    me.anim, me.anim_loaded = 1, 0xFF
                    me:setup_collision(collision.attack, collision.hits_navis, 3)
                    me.collision:set_hit_effect(sparks.blast)
                    me.collision:set_region(regions.single)
                    me.element = 1 -- fire
                    battle.play_sound(FLAME_SOUND)
                else
                    local taken = c.final_damage
                    if taken > 0 then
                        me:subtract_hp(taken)
                        if me.hp == 0 then
                            battle.effect(me.pos, PUFF_FX)
                            battle.play_sound(BLAST_SOUND)
                            c:set_region(nil)
                            me:set_lifecycle("destroy")
                            return
                        end
                    end
                    if me.timer == 0 or not field.solid(me.panel_x, me.panel_y) then
                        battle.effect(me.pos, PUFF_FX)
                        c:set_region(nil)
                        me:set_lifecycle("destroy")
                        return
                    end
                    me.timer -= 1
                end
                c:present()
            else
                -- Ignited FireRatn charges forward & turns once toward enemy!
                if c.hit_flags ~= 0 then
                    battle.effect(me.pos, HEAT_BLAST_FX)
                    battle.play_sound(BLAST_SOUND)
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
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
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + s.dir_x * 0x05_0000), int.i32(p.y + s.dir_y * 0x05_0000), 0)
                me:set_panel_from_coordinates()
                if not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                    battle.effect(me.pos, PUFF_FX)
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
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
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) and field.check(sx, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
                local r = battle.spawn(FIRERATN_OBJ_KIND)
                if r then
                    r.panel_x, r.panel_y = sx, me.panel_y
                    r.alliance, r.flip = me.alliance, me.flip
                    r.element = 1
                    r:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                end
            end
        elseif s.timer >= 20 then
            me:exit_attack()
        end
    end,
}

-- 11f. RockArm1-3 (0x091..0x093): A6BE Fam 0x1C (`0x080B2B60`) -> Atk 0x22 (`0x080D9980`):
--      Drops RockArm (`04-21` pal 0/1/2 from z=180, SFX `0xD2`) onto `(x+dir, y)`,
--      breaks panel + launches traveling ShockWave (`10-00`, SFX `0x7E` + `0x7A`)!
type RockWaveState = { tick: number, hit_done: boolean }

local ROCKARM_WAVE_KIND = new.kind {
    id = "utility/rockarm-wave",
    pool = "attack",
    state = { tick = "u8", hit_done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(SHOCKWAVE_SPRITE)
            sprite.shadow = "hidden"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local s = me.state :: RockWaveState
            s.tick = 0
            s.hit_done = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.breaking, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(SHOCKWAVE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: RockWaveState
            if c.hit_flags ~= 0 then
                s.hit_done = true
                c:set_region(nil)
            end
            s.tick += 1
            if s.tick >= 10 then
                s.tick = 0
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) or not field.solid(nx, me.panel_y) then
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                s.hit_done = false
                c.panel_x, c.panel_y = nx, me.panel_y
                c:set_region(regions.single)
                battle.play_sound(SHOCKWAVE_SOUND)
            end
            if not s.hit_done then
                c:present()
            end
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
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0xB4_0000) -- z = 180
            s.stage = 0
            s.tick = 0
            battle.play_sound(SNAKE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: RockArmObjState
            s.tick += 1
            if s.stage == 0 then
                local p = me.pos
                local nz = math.max(0, int.i32(p.z - 0x0C_0000))
                me.pos = Vec3.new(p.x, p.y, nz)
                if nz == 0 then
                    s.stage = 1
                    s.tick = 0
                    -- Smash panel + break + launch shockwave down the row!
                    battle.hitbox(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = BREAK_ELEM,
                        z = 0x10_0000,
                        region = regions.single,
                        hit_effect = sparks.breaking,
                        target = collision.hits_navis,
                        self_type = collision.breaking,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    field.break_panel(me.panel_x, me.panel_y, nil)
                    battle.effect(me.pos, GROUND_CRACK_FX)
                    battle.play_sound(CRACK_SHOT_SOUND)
                    battle.shake_camera(2, 14)
                    local wx = me.panel_x + me.facing
                    if field.valid(wx, me.panel_y) and field.solid(wx, me.panel_y) then
                        local w = battle.spawn(ROCKARM_WAVE_KIND)
                        if w then
                            w.panel_x, w.panel_y = wx, me.panel_y
                            w.alliance, w.flip = me.alliance, me.flip
                            w.element = BREAK_ELEM
                            w:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        end
                    end
                end
            else
                if s.tick >= 60 then
                    battle.effect(me.pos, PUFF_FX)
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
            if s.timer == 6 then
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local o = battle.spawn(ROCKARM_OBJ_KIND)
                    if o then
                        o.panel_x, o.panel_y = sx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = BREAK_ELEM
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(o.state :: RockArmObjState).pal = pal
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
--     - Needler1-3: Dimming 0x28 -> AtkObj 0x5C (`04-1e` pal 0/1/2, destructible turret,
--       6000t life, class 1) patrolling vertically and firing 3-needle volleys (SFX 0x7D).
--     - Team1 / Team2: Dimming 0x3F -> AtkObj 0x8D (`04-26` pal 0/4, 40 HP, 300t/600t life, class 1).
--       Team1 speeds up (`60->35->30->25->20f`) as owner takes hits & fires `10-28` (SFX 0xB6).
--       Team2 heals owner 500 HP (`owner:heal(500, true)`) whenever owner HP <= 25% max HP!
-- =============================================================================
local NEEDLER_HP: { number } = { 10, 50, 100 }

type NeedlerObjState = {
    tier: number,
    cd: number,
    volley: number,
    dir: number,
}

local function needler_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    battle.effect(me.pos, PUFF_FX)
    if me.hp == 0 then
        battle.play_sound(BLAST_SOUND)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local NEEDLER_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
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
        local s = me.state :: NeedlerObjState
        if s.cd > 1 then
            s.cd -= 1
            return
        end
        if s.volley > 0 then
            -- Fire 3-needle volley straight down the row!
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) then
                hitbox.spawn(me, {
                    panel_x = sx,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.row,
                    hit_effect = sparks.plain,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = if s.volley == 1 then 3 else 1,
                })
                battle.region_effects(sx, me.panel_y, regions.row, me.alliance, FLASH_FX, 0x10_0000)
                battle.play_sound(SPREADER_SOUND)
            end
            s.volley -= 1
            s.cd = if s.volley > 0 then 6 else 45
            return
        end
        -- Patrol up/down in column, then fire next 3-needle volley.
        local ny = me.panel_y + s.dir
        if ny < 1 or ny > 3 then
            s.dir = -s.dir
            ny = me.panel_y + s.dir
        end
        if field.valid(me.panel_x, ny) and field.check(me.panel_x, ny, SOLID_PANEL, OCCUPIED_PANEL) then
            me.panel_y = ny
            me.future_panel_y = ny
            me:set_coordinates_from_panel()
            me:update_collision_panels()
        end
        s.volley = 3
        s.cd = 15
    end,
}

local NEEDLER_KIND = new.kind {
    id = "utility/needler-turret",
    pool = "attack",
    state = { tier = "u8", cd = "u8", volley = "u8", dir = "i8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: NeedlerObjState
            local hp = NEEDLER_HP[s.tier] or 40
            me.visible = true
            local sprite = me.sprite
            sprite:load(NEEDLER_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = math.max(0, s.tier - 1)
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = hp, hp
            me.timer = 6000
            s.cd = 20
            s.volley = 3
            s.dir = 1
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            battle.play_sound(APPEAR_SOUND)
            battle.effect(me.pos, PUFF_FX)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me)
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

type NeedlerCtrlState = { tier: number }

local NEEDLER_CTRL = new.kind {
    id = "utility/needler-controller",
    pool = "effect",
    state = { tier = "u8" },
    update = dimming_chips.phases {
        name = "Needler",
        effect = function(me: Object)
            local s = me.state :: NeedlerCtrlState
            if me.phase_init == 0 then
                local user = me.related1
                if user then
                    local tx = user.panel_x + user.facing
                    local ty = user.panel_y
                    if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                        local o = battle.spawn(NEEDLER_KIND)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance, o.flip = user.alliance, user.flip
                            o:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            ;(o.state :: NeedlerObjState).tier = s.tier
                            obstacle.register(o, user.alliance, 1)
                        end
                    else
                        battle.effect(user.pos, PUFF_FX)
                    end
                end
                me.timer = 18
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t < 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function needler_hook(tier: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(NEEDLER_CTRL, user, spec)
        if o then
            (o.state :: NeedlerCtrlState).tier = tier
        end
        return o
    end
end

-- Team1 projectile (`10-28`, SFX 0xB6, 10 dmg)
type TeamShotState = { ticks: number }

local TEAM_SHOT_KIND = new.kind {
    id = "utility/team-shot",
    pool = "attack",
    state = { ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(TEAM_SHOT_SPRITE)
            sprite.shadow = "hidden"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            ;(me.state :: TeamShotState).ticks = 10
            battle.play_sound(ARRIVE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: TeamShotState
            s.ticks -= 1
            if s.ticks <= 0 then
                battle.hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.plain,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = math.max(10, me.damage),
                    stamina = me.stamina,
                    hit_mod = 1,
                })
                battle.effect(me.pos, IMPACT_FX)
                me:set_lifecycle("destroy")
                return
            end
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
    last_owner_hp: number,
}

local function team_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    battle.effect(me.pos, PUFF_FX)
    if me.hp == 0 then
        battle.play_sound(BLAST_SOUND)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local TEAM_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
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
        local s = me.state :: TeamObjState
        local owner = battle.player(me.alliance)
        if owner and not owner:status("dead") then
            if owner.hp < s.last_owner_hp then
                if s.speed_lvl < 4 then
                    s.speed_lvl += 1
                end
            end
            s.last_owner_hp = owner.hp
        end
        if s.cd > 1 then
            s.cd -= 1
            return
        end
        if s.mode == 1 then
            local tx, ty = enemy_pos(me.alliance)
            local shot = battle.spawn(TEAM_SHOT_KIND)
            if shot then
                shot.panel_x, shot.panel_y = tx, ty
                shot.alliance, shot.flip = me.alliance, me.flip
                shot:set_damage_word(int.u32(bit32.bor(math.max(10, me.damage), bit32.lshift(me.stamina, 16))))
            end
            s.cd = TEAM1_CDS[s.speed_lvl + 1] or 20
        else
            -- Team2: heal owner 500 HP whenever owner HP <= 25% max HP (ROM 0x080E8FDE, 60t CD).
            if owner and not owner:status("dead") and owner.hp > 0 and owner.hp <= math.floor(owner.max_hp / 4) then
                owner:heal(500, true)
                s.cd = 60
            else
                s.cd = 1
            end
        end
    end,
}

local TEAM_KIND = new.kind {
    id = "utility/team-ally",
    pool = "attack",
    state = { mode = "u8", cd = "u8", speed_lvl = "u8", last_owner_hp = "u16" },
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
            sprite.shadow = "with_sprite"
            sprite.palette = if s.mode == 2 then 4 else 0
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 40, 40
            me.timer = if s.mode == 2 then 600 else 300
            s.cd = if s.mode == 2 then 1 else 20
            s.speed_lvl = 0
            local owner = battle.player(me.alliance)
            s.last_owner_hp = if owner then owner.hp else 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            battle.play_sound(APPEAR_SOUND)
            battle.effect(me.pos, PUFF_FX)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me)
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

type TeamState = { mode: number }

local TEAM_CTRL = new.kind {
    id = "utility/team-controller",
    pool = "effect",
    state = { mode = "u8" },
    update = dimming_chips.phases {
        name = "Team",
        effect = function(me: Object)
            local s = me.state :: TeamState
            if me.phase_init == 0 then
                local user = me.related1
                if user then
                    local tx = user.panel_x + user.facing
                    local ty = user.panel_y
                    if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                        local o = battle.spawn(TEAM_KIND)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance, o.flip = user.alliance, user.flip
                            o:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            ;(o.state :: TeamObjState).mode = s.mode
                            obstacle.register(o, user.alliance, 1)
                        end
                    else
                        battle.effect(user.pos, PUFF_FX)
                    end
                end
                me.timer = 18
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t < 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function team_hook(mode: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(TEAM_CTRL, user, spec)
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
        flags = { "has_damage", "standard_library", "library" },
    },
    airstrm1 = {
        action = make_airstrm_action("airstrm1/action", 100),
        codes = { "A", "F", "H", "O", "S" },
        element = "null",
        family = "wind",
        class = "standard",
        rarity = 0,
        mb = 26,
        damage = 50,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "standard_library", "library" },
    },
    airstrm2 = {
        action = make_airstrm_action("airstrm2/action", 80),
        codes = { "C", "G", "H", "M", "W" },
        element = "null",
        family = "wind",
        class = "standard",
        rarity = 1,
        mb = 35,
        damage = 60,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "standard_library", "library" },
    },
    airstrm3 = {
        action = make_airstrm_action("airstrm3/action", 60),
        codes = { "A", "G", "I", "N", "V" },
        element = "null",
        family = "wind",
        class = "standard",
        rarity = 2,
        mb = 44,
        damage = 70,
        hit_param = 0,
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        lockout = 0,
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
        damage = 80,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = virus_hook(1),
    },
    bunny = {
        codes = { "A", "B", "I", "R", "L" },
        element = "elec",
        family = "elec",
        class = "standard",
        rarity = 4,
        mb = 32,
        damage = 80,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = virus_hook(2),
    },
    spikey = {
        codes = { "A", "E", "G", "R", "U" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 4,
        mb = 34,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = virus_hook(3),
    },
    swordy = {
        codes = { "D", "I", "O", "S", "W" },
        element = "null",
        family = "sword",
        class = "standard",
        rarity = 4,
        mb = 30,
        damage = 120,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = virus_hook(4),
    },
    jelly = {
        codes = { "E", "J", "L", "R", "Y" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 4,
        mb = 46,
        damage = 90,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = virus_hook(5),
    },
    mushy = {
        codes = { "C", "H", "M", "S", "Y" },
        element = "wood",
        family = "wood",
        class = "standard",
        rarity = 4,
        mb = 38,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = virus_hook(6),
    },
    momogra = {
        codes = { "G", "M", "O", "R", "U" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 4,
        mb = 38,
        damage = 110,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = virus_hook(7),
    },
    killreye = {
        codes = { "E", "I", "K", "L", "R" },
        element = "elec",
        family = "elec",
        class = "standard",
        rarity = 4,
        mb = 50,
        damage = 120,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = virus_hook(8),
    },
    scuttlst = {
        codes = { "A", "D", "E", "M", "R" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 4,
        mb = 52,
        damage = 140,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = virus_hook(9),
    },
}

return chips
