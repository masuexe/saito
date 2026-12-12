--!strict

local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local element = require("@exelib/element")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local panels = require("@exelib/panels")
local INST_WARP_OUT_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 4 }
local INST_EXPLOSION_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 }
local function inst_dim_effect(pos: Vec3, fx_spec: Effect)
    local fx = battle.effect(pos, fx_spec)
    if fx then
        fx.run_while_dimmed = true
    end
end
local APPEAR_SOUND = asset.sound("appear")
local BLAST_SOUND = asset.sound("hit-bomb")
local METEOR_FALL_SOUND = asset.sound("meteor-fall")
local METEOR_ROCK_SPRITE = asset.sprite("meteor-rock")
local METEOR_SPRITE = asset.sprite("meteor")
local METEOR_BURST_FX = new.effect { sprite = asset.sprite("burst"), anim = 0, palette = 0, steps = 19 }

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
    id = "meteor/meteor-fall",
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
                    -- ROM 0x080D6D6C..0x080D6D74: hits if panel is solid OR occupied by any actor/obstacle (`0x3E000010`), using `collision.thrown`!
                    if bit32.btest(field.flags(me.panel_x, me.panel_y), 0x3E000010) then
                        battle.hitbox(me, {
                            panel_x = me.panel_x,
                            panel_y = me.panel_y,
                            element = 1, -- fire
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.fire,
                            target = collision.hits_navis,
                            self_type = collision.thrown,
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
                if p and p.alliance == opp_side then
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
        -- A6BE 0x080DBD60 checks side and bounds. Occupancy is tested at impact.
        if not p or p.alliance ~= opp_side then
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
        if not field.check(me.panel_x, me.panel_y, panels.SOLID, panels.OCCUPIED) then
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
    [5] = obstacle.knocked_back,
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
        if s.remaining == 0 then
            s.blink_left = 60
            me.collision:set_region(nil)
            return
        end
        s.cd = (METEOR_INTERVAL[s.mode] or 20) + 1
    end,
}

local METEOR_ROCK_KIND = new.kind {
    id = "meteor/meteor-rock",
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
            local a = obstacle.react(me, "breaks")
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
    id = "meteor/meteor-controller",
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
                if field.valid(tx, ty) and field.check(tx, ty, panels.SOLID, panels.OCCUPIED) then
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

local chips: { [string]: Chip } = {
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
}

return chips
