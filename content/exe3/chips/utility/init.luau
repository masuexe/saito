--!strict
-- EXE3 Remaining Standard Utility, Elemental, Meteor, Totem, Counter, Team & Virus Chips (52 chips):
-- GrabBack, GrabRvng, NrthWind, Fanfare, Discord, Timpani, Panic,
-- RndmMetr, HoleMetr, ShotMetr, LavaCan1-3, Volcano, IceBall, LavaBall,
-- AirStrm1-3, Totem1-3, Spice1-3, CrsShld1-3, Geyser, Shake1-3, Condor,
-- Burning, FireRatn, RockArm1-3, Needler1-3, Team1, Team2,
-- Mettaur, Bunny, Spikey, Swordy, Jelly, Mushy, Momogra, KillrEye, Scuttlst.

local anims = require("../lib/anims")
local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local element = require("@exelib/element")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")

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

local INSTRUMENT_SPRITE = asset.sprite("instrument")
local METEOR_ROCK_SPRITE = asset.sprite("meteor-rock")
local METEOR_SPRITE = asset.sprite("meteor")
local TOTEM_SPRITE = asset.sprite("totem-obj")
local FLAME_SPRITE = asset.sprite("flame")
local NEEDLER_SPRITE = asset.sprite("needler")
local TEAM_SPRITE = asset.sprite("team-ally")
local TEAM_SHOT_SPRITE = asset.sprite("team-shot")

local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x0F880080

local WIND_ELEM = element.byte("null", { "wind" })
local BREAK_ELEM = element.byte("null", { "break" })

local function dim_hitbox(owner: Object, spec: HitboxSpec)
    local box = battle.hitbox(owner, spec)
    if box then
        box.run_while_dimmed = true
    end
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
-- 1. GrabBack & GrabRvng: Deals per-panel damage for each stolen panel & reclaims!
-- =============================================================================
local GRAB_REVENGE_CTRL = new.kind {
    id = "utility/grab-revenge-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "GrabRvng",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local stolen = 0
                for py = 1, 3 do
                    for px = 1, 6 do
                        local p = field.panel(px, py)
                        if p and p.home == me.alliance and p.alliance ~= me.alliance then
                            stolen += 1
                            field.set_alliance(px, py, me.alliance)
                            local cx, cy = field.center(px, py)
                            battle.effect(Vec3.new(cx, cy, 0x08_0000), FLASH_FX)
                        end
                    end
                end
                if stolen > 0 then
                    local tx, ty = enemy_pos(me.alliance)
                    dim_hitbox(me, {
                        panel_x = tx,
                        panel_y = ty,
                        element = 0,
                        z = 0x10_0000,
                        region = regions.single,
                        hit_effect = sparks.impact,
                        target = collision.hits_navis,
                        self_type = collision.piercing,
                        damage = me.damage * stolen,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    local cx, cy = field.center(tx, ty)
                    battle.effect(Vec3.new(cx, cy, 0x10_0000), IMPACT_FX)
                    battle.play_sound(BLAST_SOUND)
                    battle.shake_camera(2, 12)
                else
                    battle.play_sound(APPEAR_SOUND)
                end
                me.timer = 20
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
--    ROM Dimming 0x26 (0x080FB168) -> AtkObj 0x58 (0x080E0F5C):
--    40 HP destructible obstacle (`04-1f` pal 0/1/2, 6000t life, class 1).
--    Periodically every 80/120/120t: Fanfare invulns user (0xF6),
--    Discord confuses enemies (0xF7), Timpani immobilizes enemies + shakes (0xF8).
-- =============================================================================
-- mode: 1 = fanfare, 2 = discord, 3 = timpani
type InstObjState = { mode: number, cd: number }

local INST_CD: { number } = { 80, 120, 120 }

local function inst_destroy(me: Object)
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

local INSTRUMENT_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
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
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        local s = me.state :: InstObjState
        if s.cd > 1 then
            s.cd -= 1
            return
        end
        s.cd = INST_CD[s.mode] or 120
        if s.mode == 1 then
            local user = battle.player(me.alliance)
            if user and not user:status("dead") then
                user:set_status("invulnerable", true)
                user:set_status_timer("invulnerable", 80)
                battle.effect(user.pos, HEAL_FX)
            end
            battle.play_sound(FANFARE_SOUND)
        elseif s.mode == 2 then
            battle.hitbox(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 0,
                z = 0x10_0000,
                region = regions.other_area[me.alliance],
                hit_effect = nil,
                target = collision.hits_navis,
                self_type = collision.piercing,
                damage = 0,
                hit_mod = 0,
                status = statuses.confuse,
            })
            battle.region_effects(me.panel_x, me.panel_y, regions.other_area[me.alliance], me.alliance, CONFUSE_FX, 0x10_0000)
            battle.play_sound(DISCORD_SOUND)
        else
            battle.hitbox(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 0,
                z = 0x10_0000,
                region = regions.other_area[me.alliance],
                hit_effect = nil,
                target = collision.hits_navis,
                self_type = collision.piercing,
                damage = 0,
                hit_mod = 0,
                status = statuses.immobilize,
            })
            battle.region_effects(me.panel_x, me.panel_y, regions.other_area[me.alliance], me.alliance, ELEC_FX, 0x10_0000)
            battle.shake_camera(2, 30)
            battle.play_sound(TIMPANI_SOUND)
        end
    end,
}

local INSTRUMENT_KIND = new.kind {
    id = "utility/instrument-obstacle",
    pool = "attack",
    state = { mode = "u8", cd = "u8" },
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
            sprite.shadow = "with_sprite"
            sprite.palette = math.max(0, s.mode - 1)
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 40, 40
            me.timer = 6000
            s.cd = 1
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
                local fn = INSTRUMENT_ACTIONS[a]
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

type InstState = { mode: number }

local INSTRUMENT_CTRL = new.kind {
    id = "utility/instrument-controller",
    pool = "effect",
    state = { mode = "u8" },
    update = dimming_chips.phases {
        name = "Music",
        effect = function(me: Object)
            local s = me.state :: InstState
            if me.phase_init == 0 then
                local user = me.related1
                if user then
                    local tx = user.panel_x + user.facing
                    local ty = user.panel_y
                    if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                        local o = battle.spawn(INSTRUMENT_KIND)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance, o.flip = user.alliance, user.flip
                            ;(o.state :: InstObjState).mode = s.mode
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

local function inst_hook(mode: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(INSTRUMENT_CTRL, user, spec)
        if o then
            local st = o.state :: InstState
            st.mode = mode
        end
        return o
    end
end

-- =============================================================================
-- 4. Panic: Wave that confuses the opponent!
-- =============================================================================
local PANIC_ACTION = new.action {
    id = "panic/action",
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
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) then
                battle.hitbox(me, {
                    panel_x = sx,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.row,
                    hit_effect = sparks.plain,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = 0,
                    hit_mod = 0,
                    status = statuses.confuse,
                })
                battle.region_effects(sx, me.panel_y, regions.row, me.alliance, CONFUSE_FX, 0x10_0000)
                battle.play_sound(CONFUSE_SOUND)
            end
        end
        s.timer += 1
        if s.timer >= 18 then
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
-- 6. LavaCan1-3, Volcano, IceBall, LavaBall
-- =============================================================================
local function make_lavacan_action(id: string): Action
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
            end
            if s.timer == 6 then
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local tx, ty = me.panel_x + me.facing * 2, me.panel_y
                local opp_side = bit32.bxor(me.alliance, 1)
                for _, opp in battle.alive_actors(opp_side) do
                    if opp.panel_y == me.panel_y and (opp.panel_x - me.panel_x) * me.facing > 0 and not opp:status("dead") then
                        tx = opp.panel_x
                        break
                    end
                end
                if field.valid(tx, ty) then
                    battle.hitbox(me, {
                        panel_x = tx,
                        panel_y = ty,
                        element = 1, -- fire
                        z = 0x10_0000,
                        region = regions.single,
                        hit_effect = sparks.fire,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = damage,
                        hit_mod = 3,
                    })
                    field.set_type(tx, ty, "lava")
                    local cx, cy = field.center(tx, ty)
                    battle.effect(Vec3.new(cx, cy, 0x10_0000), LAVACAN_FX)
                    battle.play_sound(CANNON_SOUND)
                end
            end
            s.timer += 1
            if s.timer >= 18 then
                me:exit_attack()
            end
        end,
    }
end

local VOLCANO_ACTION = new.action {
    id = "volcano/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ActTimer)
        if me.step_init == 0 then
            me:set_animation(anims.FLAMETHROWER)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
        end
        if s.timer == 6 then
            local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            local erupted = false
            for py = 1, 3 do
                for px = 1, 6 do
                    local p = field.panel(px, py)
                    if p and p.kind == "lava" then
                        erupted = true
                        battle.hitbox(me, {
                            panel_x = px,
                            panel_y = py,
                            element = 1, -- fire
                            z = 0x10_0000,
                            region = regions.plus,
                            hit_effect = sparks.fire,
                            target = collision.hits_navis,
                            self_type = collision.piercing,
                            damage = damage,
                            hit_mod = 3,
                        })
                        battle.region_effects(px, py, regions.plus, me.alliance, VOLCANO_FX, 0x10_0000)
                    end
                end
            end
            if not erupted then
                local tx, ty = enemy_pos(me.alliance)
                battle.hitbox(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = 1,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.fire,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = damage,
                    hit_mod = 3,
                })
                local cx, cy = field.center(tx, ty)
                battle.effect(Vec3.new(cx, cy, 0x10_0000), VOLCANO_FX)
            end
            battle.play_sound(BLAST_SOUND)
            battle.shake_camera(2, 12)
        end
        s.timer += 1
        if s.timer >= 20 then
            me:exit_attack()
        end
    end,
}

local function make_elem_ball_action(id: string, elem: number, panel_type: PanelType): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.BOMB_THROW)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                battle.play_sound(THROW_SOUND)
                me.step_init = 4
            end
            if s.timer == 10 then
                local tx = me.panel_x + me.facing * 3
                local ty = me.panel_y
                if field.valid(tx, ty) then
                    local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    battle.hitbox(me, {
                        panel_x = tx,
                        panel_y = ty,
                        element = elem,
                        z = 0x10_0000,
                        region = regions.single,
                        hit_effect = if elem == 2 then sparks.aqua else sparks.fire,
                        target = collision.hits_navis,
                        self_type = collision.thrown,
                        damage = damage,
                        hit_mod = 3,
                        status = if elem == 2 then statuses.freeze else nil,
                    })
                    field.set_type(tx, ty, panel_type)
                    local cx, cy = field.center(tx, ty)
                    battle.effect(Vec3.new(cx, cy, 0x10_0000), if elem == 2 then ICE_FX else METEOR_FX)
                    battle.play_sound(if elem == 2 then FREEZE_SOUND else BLAST_SOUND)
                end
            end
            s.timer += 1
            if s.timer >= 20 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 7. AirStrm1-3: Fires 3 rapid wind gusts down the row!
-- =============================================================================
local function make_airstrm_action(id: string): Action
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
            end
            if s.timer == 4 or s.timer == 10 or s.timer == 16 then
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    battle.hitbox(me, {
                        panel_x = sx,
                        panel_y = me.panel_y,
                        element = WIND_ELEM,
                        z = 0x10_0000,
                        region = regions.row,
                        hit_effect = sparks.plain,
                        target = collision.hits_navis,
                        self_type = collision.piercing,
                        damage = damage,
                        hit_mod = if s.timer == 16 then 3 else 1,
                    })
                    battle.region_effects(sx, me.panel_y, regions.row, me.alliance, TORNADO_FX, 0x10_0000)
                    battle.play_sound(WIND_SOUND)
                end
            end
            s.timer += 1
            if s.timer >= 24 then
                me:exit_attack()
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
                    battle.play_sound(BLAST_SOUND)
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
-- 10. CrsShld1-3: Guard shield counter throwing a crushing cross on block!
-- =============================================================================
type CrsState = { timer: number, countered: boolean }

local function make_crsshld_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16", countered = "bool" },
        update = function(me: Object, s: CrsState)
            if me.step_init == 0 then
                me:set_animation(anims.idle(me))
                me:set_status("guard", true)
                me:set_status("using_action", true)
                s.timer = 0
                s.countered = false
                battle.play_sound(SHIELD_SOUND)
                battle.effect(me.pos, HEAL_FX)
                me.step_init = 4
                return
            end
            if not s.countered and me.collision.guard_dirs ~= 0 then
                s.countered = true
                local tx, ty = enemy_pos(me.alliance)
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                battle.hitbox(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = BREAK_ELEM,
                    z = 0x10_0000,
                    region = regions.plus,
                    hit_effect = sparks.breaking,
                    target = collision.hits_navis,
                    self_type = collision.piercing_break,
                    damage = damage,
                    hit_mod = 3,
                })
                battle.region_effects(tx, ty, regions.plus, me.alliance, IMPACT_FX, 0x10_0000)
                battle.play_sound(GUARD_SOUND)
                battle.play_sound(BLAST_SOUND)
            end
            s.timer += 1
            if s.timer >= 42 then
                me:set_status("guard", false)
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 11. Geyser, Shake1-3, Condor, Burning, FireRatn, RockArm1-3
-- =============================================================================
local GEYSER_ACTION = new.action {
    id = "geyser/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ActTimer)
        if me.step_init == 0 then
            me:set_animation(anims.buster_shoot(me))
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
        end
        if s.timer == 8 then
            local tx = me.panel_x + me.facing * 3
            local ty = me.panel_y
            if field.valid(tx, ty) then
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                battle.hitbox(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = 2, -- aqua
                    z = 0x10_0000,
                    region = regions.square,
                    hit_effect = sparks.aqua,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = damage,
                    hit_mod = 3,
                })
                battle.region_effects(tx, ty, regions.square, me.alliance, BUBBLE_SPLASH_FX, 0x10_0000)
                battle.play_sound(BLAST_SOUND)
                battle.shake_camera(2, 12)
            end
        end
        s.timer += 1
        if s.timer >= 20 then
            me:exit_attack()
        end
    end,
}

local function make_shake_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.BOMB_THROW)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                battle.play_sound(THROW_SOUND)
                me.step_init = 4
            end
            if s.timer == 10 then
                local tx = me.panel_x + me.facing * 3
                local ty = me.panel_y
                if field.valid(tx, ty) then
                    local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    battle.hitbox(me, {
                        panel_x = tx,
                        panel_y = ty,
                        element = 0,
                        z = 0x10_0000,
                        region = regions.region_1d,
                        hit_effect = sparks.impact,
                        target = collision.hits_navis,
                        self_type = collision.thrown,
                        damage = damage,
                        hit_mod = 3,
                    })
                    battle.region_effects(tx, ty, regions.region_1d, me.alliance, GROUND_CRACK_FX, 0x10_0000)
                    battle.play_sound(BLAST_SOUND)
                    battle.shake_camera(2, 10)
                end
            end
            s.timer += 1
            if s.timer >= 20 then
                me:exit_attack()
            end
        end,
    }
end

local CONDOR_ACTION = new.action {
    id = "condor/action",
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
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) then
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                battle.hitbox(me, {
                    panel_x = sx,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.deep_fan,
                    hit_effect = sparks.impact,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = damage,
                    hit_mod = 3,
                })
                battle.region_effects(sx, me.panel_y, regions.deep_fan, me.alliance, WIND_FX, 0x10_0000)
                battle.play_sound(WIND_SOUND)
            end
        end
        s.timer += 1
        if s.timer >= 20 then
            me:exit_attack()
        end
    end,
}

local BURNING_ACTION = new.action {
    id = "burning/action",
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
            local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            battle.hitbox(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 1, -- fire
                z = 0x10_0000,
                region = regions.region_2a,
                hit_effect = sparks.fire,
                target = collision.hits_navis,
                self_type = collision.piercing,
                damage = damage,
                hit_mod = 3,
            })
            battle.region_effects(me.panel_x, me.panel_y, regions.region_2a, me.alliance, FLAME_FX, 0x10_0000)
            battle.play_sound(BLAST_SOUND)
            battle.shake_camera(2, 12)
        end
        s.timer += 1
        if s.timer >= 20 then
            me:exit_attack()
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
        end
        if s.timer == 6 then
            local tx, ty = enemy_pos(me.alliance)
            local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            battle.hitbox(me, {
                panel_x = tx,
                panel_y = ty,
                element = 1, -- fire blast rat
                z = 0x10_0000,
                region = regions.plus,
                hit_effect = sparks.blast,
                target = collision.hits_navis,
                self_type = collision.piercing,
                damage = damage,
                hit_mod = 3,
            })
            local cx, cy = field.center(tx, ty)
            battle.effect(Vec3.new(cx, cy, 0x10_0000), RATTON_FX)
            battle.region_effects(tx, ty, regions.plus, me.alliance, HEAT_BLAST_FX, 0x10_0000)
            battle.play_sound(BLAST_SOUND)
            battle.shake_camera(2, 12)
        end
        s.timer += 1
        if s.timer >= 20 then
            me:exit_attack()
        end
    end,
}

local function make_rockarm_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.THROW_LOW)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
            end
            if s.timer == 6 then
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    battle.hitbox(me, {
                        panel_x = sx,
                        panel_y = me.panel_y,
                        element = BREAK_ELEM,
                        z = 0x10_0000,
                        region = regions.long,
                        hit_effect = sparks.breaking,
                        target = collision.hits_navis,
                        self_type = collision.breaking,
                        damage = damage,
                        hit_mod = 3,
                    })
                    battle.region_effects(sx, me.panel_y, regions.long, me.alliance, GROUND_CRACK_FX, 0x10_0000)
                    field.break_panel(sx, me.panel_y)
                    battle.play_sound(CRACK_SOUND)
                    battle.shake_camera(2, 10)
                end
            end
            s.timer += 1
            if s.timer >= 20 then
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
                battle.hitbox(me, {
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
-- 13. Virus-Breeder Standard Chips (9 chips -> completes 200/200 Standard Library!):
-- Mettaur, Bunny, Spikey, Swordy, Jelly, Mushy, Momogra, KillrEye, Scuttlst.
-- =============================================================================
-- kind: 1=Mettaur, 2=Bunny, 3=Spikey, 4=Swordy, 5=Jelly, 6=Mushy, 7=Momogra, 8=KillrEye, 9=Scuttlst
type VirusState = { vkind: number }

local VIRUS_CTRL = new.kind {
    id = "utility/virus-controller",
    pool = "effect",
    state = { vkind = "u8" },
    update = dimming_chips.phases {
        name = "Virus",
        effect = function(me: Object)
            local s = me.state :: VirusState
            if me.phase_init == 0 then
                battle.play_sound(APPEAR_SOUND)
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 8 then
                local tx, ty = enemy_pos(me.alliance)
                local vk = s.vkind
                local elem = if vk == 2 or vk == 8
                    then 3
                    elseif vk == 3 then 1
                    elseif vk == 6 then 4
                    else 0
                local region = if vk == 4
                    then regions.wide
                    elseif vk == 3 or vk == 8 then regions.row
                    elseif vk == 9 then regions.plus
                    else regions.single
                local spark = if elem == 3
                    then sparks.elec
                    elseif elem == 1 then sparks.fire
                    elseif elem == 4 then sparks.wood
                    else sparks.plain
                local fx = if elem == 3
                    then ELEC_FX
                    elseif elem == 1 then FIRE_FX
                    elseif elem == 4 then WOOD_FX
                    elseif vk == 4 then SLASH_FX
                    else IMPACT_FX
                local status: Status? = if vk == 2
                    then statuses.paralyze
                    elseif vk == 6 then statuses.confuse
                    else nil
                dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = elem,
                    z = 0x10_0000,
                    region = region,
                    hit_effect = spark,
                    target = collision.hits_navis,
                    self_type = if vk == 4 then collision.slash else collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                    status = status,
                })
                battle.region_effects(tx, ty, region, me.alliance, fx, 0x10_0000)
                battle.play_sound(if vk == 4 then SWING_SOUND else BLAST_SOUND)
                battle.shake_camera(1, 8)
            end
            me.timer += 1
            if me.timer >= 24 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function virus_hook(vkind: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(VIRUS_CTRL, user, spec)
        if o then
            local st = o.state :: VirusState
            st.vkind = vkind
        end
        return o
    end
end

-- =============================================================================
-- Chip Definitions (52 chips, exact metadata from compat/chips.toml)
-- =============================================================================
local grabback: Chip = {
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
}

local grabrvng: Chip = {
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
}

local nrthwind: Chip = {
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
}

local fanfare: Chip = {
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
}

local discord: Chip = {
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
}

local timpani: Chip = {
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
}

local panic: Chip = {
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
}

local rndmmetr: Chip = {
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
}

local holemetr: Chip = {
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
}

local shotmetr: Chip = {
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
}

local lavacan1: Chip = {
    action = make_lavacan_action("lavacan1/action"),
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
}

local lavacan2: Chip = {
    action = make_lavacan_action("lavacan2/action"),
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
}

local lavacan3: Chip = {
    action = make_lavacan_action("lavacan3/action"),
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
}

local volcano: Chip = {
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
}

local iceball: Chip = {
    action = make_elem_ball_action("iceball/action", 2, "ice"),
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
}

local lavaball: Chip = {
    action = make_elem_ball_action("lavaball/action", 1, "lava"),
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
}

local airstrm1: Chip = {
    action = make_airstrm_action("airstrm1/action"),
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
}

local airstrm2: Chip = {
    action = make_airstrm_action("airstrm2/action"),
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
}

local airstrm3: Chip = {
    action = make_airstrm_action("airstrm3/action"),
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
}

local totem1: Chip = {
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
}

local totem2: Chip = {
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
}

local totem3: Chip = {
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
}

local spice1: Chip = {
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
}

local spice2: Chip = {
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
}

local spice3: Chip = {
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
}

local crsshld1: Chip = {
    action = make_crsshld_action("crsshld1/action"),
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
}

local crsshld2: Chip = {
    action = make_crsshld_action("crsshld2/action"),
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
}

local crsshld3: Chip = {
    action = make_crsshld_action("crsshld3/action"),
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
}

local geyser: Chip = {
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
}

local shake1: Chip = {
    action = make_shake_action("shake1/action"),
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
}

local shake2: Chip = {
    action = make_shake_action("shake2/action"),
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
}

local shake3: Chip = {
    action = make_shake_action("shake3/action"),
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
}

local condor: Chip = {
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
}

local burning: Chip = {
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
}

local fireratn: Chip = {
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
}

local rockarm1: Chip = {
    action = make_rockarm_action("rockarm1/action"),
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
}

local rockarm2: Chip = {
    action = make_rockarm_action("rockarm2/action"),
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
}

local rockarm3: Chip = {
    action = make_rockarm_action("rockarm3/action"),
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
}

local needler1: Chip = {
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
}

local needler2: Chip = {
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
}

local needler3: Chip = {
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
}

local team1: Chip = {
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
}

local team2: Chip = {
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
}

local mettaur: Chip = {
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
}

local bunny: Chip = {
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
}

local spikey: Chip = {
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
}

local swordy: Chip = {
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
}

local jelly: Chip = {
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
}

local mushy: Chip = {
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
}

local momogra: Chip = {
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
}

local killreye: Chip = {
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
}

local scuttlst: Chip = {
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
}

return {
    grabback = grabback,
    grabrvng = grabrvng,
    nrthwind = nrthwind,
    fanfare = fanfare,
    discord = discord,
    timpani = timpani,
    panic = panic,
    rndmmetr = rndmmetr,
    holemetr = holemetr,
    shotmetr = shotmetr,
    lavacan1 = lavacan1,
    lavacan2 = lavacan2,
    lavacan3 = lavacan3,
    volcano = volcano,
    iceball = iceball,
    lavaball = lavaball,
    airstrm1 = airstrm1,
    airstrm2 = airstrm2,
    airstrm3 = airstrm3,
    totem1 = totem1,
    totem2 = totem2,
    totem3 = totem3,
    spice1 = spice1,
    spice2 = spice2,
    spice3 = spice3,
    crsshld1 = crsshld1,
    crsshld2 = crsshld2,
    crsshld3 = crsshld3,
    geyser = geyser,
    shake1 = shake1,
    shake2 = shake2,
    shake3 = shake3,
    condor = condor,
    burning = burning,
    fireratn = fireratn,
    rockarm1 = rockarm1,
    rockarm2 = rockarm2,
    rockarm3 = rockarm3,
    needler1 = needler1,
    needler2 = needler2,
    needler3 = needler3,
    team1 = team1,
    team2 = team2,
    mettaur = mettaur,
    bunny = bunny,
    spikey = spikey,
    swordy = swordy,
    jelly = jelly,
    mushy = mushy,
    momogra = momogra,
    killreye = killreye,
    scuttlst = scuttlst,
}
