--!strict

local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local regions = require("@exelib/regions")
local statuses = require("../rules/status")
local panels = require("@exelib/panels")
local APPEAR_SOUND = asset.sound("appear")
local BLAST_SOUND = asset.sound("hit-bomb")
local FANFARE_SOUND = asset.sound("fanfare")
local DISCORD_SOUND = asset.sound("discord")
local TIMPANI_SOUND = asset.sound("timpani")
local INSTRUMENT_SPRITE = asset.sprite("instrument")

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
        -- ROM 0x080C1876: 2-tick invulnerability window without truncating longer existing invulnerability (e.g. BugStyle 600t).
        for _, actor in battle.alive_actors(me.alliance) do
            if not actor:status("dead") then
                if actor:status_timer("invulnerable") < 2 then
                    actor:set_status_timer("invulnerable", 2)
                end
                actor:set_status("invulnerable", true)
            end
        end
    elseif mode == 2 then
        -- ROM 0x080C1882: whole-field (`0x80`), element 5, `thrown_piercing` (`row 0x0C` invis+thrown-pierce, no Shadow-pierce), 4t Confuse (`0x23`).
        battle.hitbox(me, {
            panel_x = me.panel_x,
            panel_y = me.panel_y,
            element = 5,
            z = 0,
            region = regions.field,
            hit_effect = nil,
            target = collision.hits_navis,
            self_type = collision.thrown_piercing,
            damage = 0,
            stamina = 0,
            hit_mod = 0,
            status = statuses.confuse_4,
        })
    else
        -- ROM 0x080C18A0: all solid panels (`0x83`), element 5, `thrown_piercing`, 60t Immobilize (`0x41`) + shake(2, 30).
        battle.hitbox(me, {
            panel_x = me.panel_x,
            panel_y = me.panel_y,
            element = 5,
            z = 0,
            region = regions.solid,
            hit_effect = nil,
            target = collision.hits_navis,
            self_type = collision.thrown_piercing,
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
    [5] = obstacle.knocked_back,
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
    id = "instruments/instrument-obstacle",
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
    id = "instruments/instrument-controller",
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
                if field.valid(tx, ty) and field.check(tx, ty, panels.SOLID, panels.OCCUPIED) then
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

local chips: { [string]: Chip } = {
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
}

return chips
