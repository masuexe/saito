--!strict
-- EXE2 Field, Obstacle, Sensor, Cloud, Meteor, Summon & Guard Chips (30 chips):
--   guard (blocks hit & fires 40-dmg shockwave!), panlout1, panlout3, lineout,
--   timebom1, timebom2, timebom3, mine, frntsnsr, dblsnsr,
--   satelit1, satelit2, satelit3, remobit1, remobit2, remobit3,
--   lilcloud, medcloud, bigcloud, meteor9, meteor12, meteor15, meteor18, meteors,
--   geyser, lavadrag, godstone, oldwood, whirlpl, blckhole.

local anims = require("../lib/anims")
local collision = require("../rules/collision")
local crack = require("../lib/crack")
local dimming_chips = require("@exelib/dimming")
local guard_lib = require("../lib/guard")
local hitbox = require("../lib/hitbox")
local projectile = require("../objects/projectile")
local regions = require("@exelib/regions")
local shield = require("../objects/shield")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")

local SHOCKWAVE_SPRITE = asset.sprite("shockwave")
local TIMEBOMB_SPRITE = asset.sprite("timebomb")
local CUBE_SPRITE = asset.sprite("cube")
local BUBBLE_SPRITE = asset.sprite("bubble-status")
local SPREADER_SHOT_SPRITE = asset.sprite("spreader-shot")

local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 24 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local PARA_FX = new.effect { sprite = asset.sprite("paralyze-fx"), anim = 0, palette = 0, steps = 8 }

local SHOCKWAVE_SOUND = asset.sound("shockwave")
local BLAST_SOUND = asset.sound("hit-bomb")
local BIG_BLAST_SOUND = asset.sound("big-explosion")
local CRACK_SOUND = asset.sound("panel-crack")
local TICK_SOUND = asset.sound("timebomb-tick")
local LAST_TICK_SOUND = asset.sound("timebomb-last")
local APPEAR_SOUND = asset.sound("appear")
local LIGHTNING_SOUND = asset.sound("lightning")
local BUBBLE_SOUND = asset.sound("bubble")
local FLAME_SOUND = asset.sound("flamethrower")
local QUAKE_SOUND = asset.sound("quake")
local WIND_SOUND = asset.sound("wind")
local THROW_SOUND = asset.sound("minibomb-throw")

local SOLID_PANEL = 0x10
local OCCUPIED_PANEL = 0x3F880080

local function random_enemy_panel(side: number, free_only: boolean): (number, number)
    local opp_side = bit32.bxor(side, 1)
    local list: { number } = {}
    for y = 1, 3 do
        for x = 1, 6 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and p.kind ~= "missing" then
                if not free_only or field.check(x, y, SOLID_PANEL, OCCUPIED_PANEL) then
                    table.insert(list, bit32.bor(x, bit32.lshift(y, 4)))
                end
            end
        end
    end
    if #list == 0 then
        local opp = battle.player(opp_side)
        if opp then
            return opp.panel_x, opp.panel_y
        end
        return if side == 0 then 5 else 2, 2
    end
    local pick = list[(battle.rng_positive() % #list) + 1]
    return bit32.band(pick, 7), bit32.rshift(pick, 4)
end

-- =============================================================================
-- 1. Guard (Chip 111): 26f shield that fires a 40-dmg shockwave when struck!
-- =============================================================================
type GuardWaveState = { tick: number, spawned_next: boolean }

local GUARD_WAVE_KIND: Kind
GUARD_WAVE_KIND = new.kind {
    id = "field/guard-shockwave",
    pool = "attack",
    state = { tick = "u8", spawned_next = "bool" },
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
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local s = me.state :: GuardWaveState
            s.tick = 0
            s.spawned_next = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.shock)
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            battle.play_sound(SHOCKWAVE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: GuardWaveState
            s.tick += 1
            if not s.spawned_next and s.tick >= 12 then
                s.spawned_next = true
                local nx = me.panel_x + me.facing
                if field.valid(nx, me.panel_y) and field.solid(nx, me.panel_y) then
                    local next_cell = battle.spawn(GUARD_WAVE_KIND)
                    if next_cell then
                        next_cell.panel_x, next_cell.panel_y = nx, me.panel_y
                        next_cell.alliance, next_cell.flip = me.alliance, me.flip
                        next_cell.element = 0
                        next_cell:set_damage_word(me.damage)
                    end
                end
            end
            if s.tick >= 24 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local GUARD_SHIELD_LOOK = shield.look { anim = 0, fade_anim = 2 }

local GUARD_ACTION = guard_lib.action {
    id = "guard/action",
    ticks = 26,
    shield = GUARD_SHIELD_LOOK,
    counter = function(me: Object, x: number, y: number, _damage: number)
        if field.valid(x, y) and field.solid(x, y) then
            local w = battle.spawn(GUARD_WAVE_KIND)
            if w then
                w.panel_x, w.panel_y = x, y
                w.alliance, w.flip = me.alliance, me.flip
                w.element = 0
                w:set_damage_word(int.u32(40 + me.extra))
            end
        end
    end,
}

-- =============================================================================
-- 2. LineOut (Chip 115): Dimming row blast + breaks unoccupied panels!
-- =============================================================================
local LINEOUT_CTRL = new.kind {
    id = "field/lineout-controller",
    pool = "effect",
    state = { bonus = "u16" },
    update = dimming_chips.phases {
        name = "LineOut",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local s = me.state :: { bonus: number }
                local word = dimming_chips.damage_plus(me, s.bonus)
                local dmg = bit32.band(word, 0xFFFF)
                local stam = bit32.rshift(word, 16)
                local user = me.related1 or battle.player(me.alliance)
                local sx = (if user then user.panel_x else me.panel_x) + (if me.alliance == 0 then 1 else -1)
                local ry = if user then user.panel_y else me.panel_y
                local dir = if me.alliance == 0 then 1 else -1
                local x = sx
                while x >= 1 and x <= 6 do
                    hitbox.dim(me, {
                        panel_x = x,
                        panel_y = ry,
                        element = 1, -- fire
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.fire,
                        target = collision.hits_navis,
                        self_type = collision.breaking,
                        damage = dmg,
                        stamina = stam,
                        hit_mod = 3,
                    })
                    field.break_empty(x, ry)
                    local cx, cy = field.center(x, ry)
                    local fx = battle.effect(Vec3.new(cx, cy, 0), BLAST_FX)
                    if fx then
                        fx.run_while_dimmed = true
                    end
                    x += dir
                end
                battle.play_sound(CRACK_SOUND)
                me.timer = 24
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

-- =============================================================================
-- 3. TimeBom1..3 (Chips 88..90): Class-1 40/60/80-HP countdown obstacle on frontmost
--    enemy column blasting entire territory for Null (`0xED`)!
-- =============================================================================
local function frontmost_enemy_free_panel(side: number): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local start_x, end_x, step_x = if side == 0 then 1 else 6, if side == 0 then 6 else 1, if side == 0 then 1 else -1
    local x = start_x
    while (step_x > 0 and x <= end_x) or (step_x < 0 and x >= end_x) do
        local rows: { number } = {}
        for y = 1, 3 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and field.check(x, y, SOLID_PANEL, OCCUPIED_PANEL) then
                table.insert(rows, y)
            end
        end
        if #rows > 0 then
            local ry = rows[(battle.rng_positive() % #rows) + 1]
            return x, ry
        end
        x += step_x
    end
    return nil, nil
end

type TimeBomState = { sub: number, ticks: number, init_hp: number }

local TIMEBOM_OBJ = new.kind {
    id = "field/timebomb",
    pool = "attack",
    state = { sub = "u8", ticks = "u16", init_hp = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: TimeBomState
            me.visible = true
            local sp = me.sprite
            sp:load(TIMEBOMB_SPRITE)
            sp.shadow = "ground"
            sp:set_flip(0)
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            local hp = if s.init_hp > 0 then s.init_hp else 40
            me.hp, me.max_hp = hp, hp
            me.timer = 6000
            s.sub = 0
            s.ticks = 60
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(TICK_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            me:take_damage(0)
            me:hit_spark()
            if battle.over() or me.hp <= 0 or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                obstacle.unregister(me)
                battle.effect(me.pos, PUFF_FX)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: TimeBomState
            s.ticks -= 1
            if s.ticks == 0 then
                if s.sub < 2 then
                    s.sub += 1
                    s.ticks = 60
                    me.anim, me.anim_loaded = 1 + s.sub, 0xFF
                    battle.play_sound(TICK_SOUND)
                elseif s.sub == 2 then
                    s.sub = 3
                    s.ticks = 30
                    me.anim, me.anim_loaded = 4, 0xFF
                    battle.play_sound(LAST_TICK_SOUND)
                else
                    local cur_p = field.panel(me.panel_x, me.panel_y)
                    local target_side = if cur_p then cur_p.alliance else bit32.bxor(me.alliance, 1)
                    local atk_side = bit32.bxor(target_side, 1)
                    me.alliance = atk_side
                    local area = regions.other_area[atk_side]
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0, -- Null (`AE2E` `0x080AA968`)!
                        z = 0,
                        region = area,
                        hit_effect = sparks.blast,
                        target = collision.hits_both_sides,
                        self_type = collision.piercing,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.region_effects(me.panel_x, me.panel_y, area, atk_side, BLAST_FX, 0)
                    battle.play_sound(BIG_BLAST_SOUND)
                    battle.shake_camera(1, 30)
                    c:set_region(nil)
                    obstacle.unregister(me)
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

type TimeBomCtrlState = { bonus: number, hp: number }

local TIMEBOM_CTRL = new.kind {
    id = "field/timebomb-controller",
    pool = "effect",
    state = { bonus = "u16", hp = "u16" },
    update = dimming_chips.phases {
        name = "TimeBomb",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local s = me.state :: TimeBomCtrlState
                local rx, ry = frontmost_enemy_free_panel(me.alliance)
                if rx and ry and field.valid(rx, ry) and field.check(rx, ry, SOLID_PANEL, OCCUPIED_PANEL) then
                    local o = battle.spawn(TIMEBOM_OBJ)
                    if o then
                        o.panel_x, o.panel_y = rx, ry
                        o.alliance, o.flip = me.alliance, me.flip
                        o.hp, o.max_hp = s.hp, s.hp
                        ;(o.state :: TimeBomState).init_hp = s.hp
                        o:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                        o.run_while_dimmed = true
                        obstacle.register(o, me.alliance, 1)
                    end
                end
                me.timer = 20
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

-- =============================================================================
-- 4. Mine (Chip 94): Class-0 hidden trap on random enemy panel dealing 300 on step!
--    AE2E `DimChip29_Mine` (`0x080C6318`): shows `"Mine"` on BOTH consoles (`hidden = false`),
--    evicts Class-1 object AND registers in Class-0 (`2`/side FIFO)!
-- =============================================================================
local MINE_OBJ = new.kind {
    id = "field/mine-trap",
    pool = "attack",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = false
            me.hp, me.max_hp = 1, 1
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.timer = 6000
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() or me.hp == 0 or not field.solid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local opp_side = bit32.bxor(me.alliance, 1)
            for _, opp in battle.alive_actors(opp_side) do
                if opp.panel_x == me.panel_x and opp.panel_y == me.panel_y and not opp:status("dead") then
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.blast,
                        target = collision.hits_navis,
                        self_type = collision.mine,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.effect(me.pos, BLAST_FX)
                    battle.play_sound(BIG_BLAST_SOUND)
                    obstacle.unregister(me)
                    me:set_lifecycle("destroy")
                    return
                end
            end
            me.timer -= 1
            if me.timer <= 0 then
                obstacle.unregister(me)
                me:set_lifecycle("destroy")
            end
        else
            me:destroy()
        end
    end,
}

local MINE_CTRL = new.kind {
    id = "field/mine-controller",
    pool = "effect",
    state = { bonus = "u16" },
    update = dimming_chips.phases {
        name = "Mine",
        hidden = false,
        effect = function(me: Object)
            if me.phase_init == 0 then
                local s = me.state :: { bonus: number }
                local rx, ry = random_enemy_panel(me.alliance, true)
                local o = battle.spawn(MINE_OBJ)
                if o then
                    o.panel_x, o.panel_y = rx, ry
                    o.alliance, o.flip = me.alliance, me.flip
                    o.hp, o.max_hp = 1, 1
                    o:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                    -- Evict active Class-1 summon (`0x080861BE`) and register in Class-0 (`2`/side FIFO)!
                    obstacle.register(o, me.alliance, 1)
                    obstacle.unregister(o)
                    obstacle.register(o, me.alliance, 0)
                end
                battle.play_sound(APPEAR_SOUND)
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

-- =============================================================================
-- 5. FrntSnsr (95) & DblSnsr (96): Destructible sensor eye firing on enemy entry!
-- =============================================================================
type SensorState = { double_diag: boolean }

local SENSOR_SHOT = projectile.variant {
    id = "field/sensor-shot",
    collision = { is = collision.attack, hits = collision.hits_navis },
    hit_mod = 3,
    element = "null",
    spark = sparks.impact,
}

local SENSOR_OBJ = new.kind {
    id = "field/sensor",
    pool = "attack",
    state = { double_diag = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPREADER_SHOT_SPRITE)
            sp.shadow = "with_sprite"
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 100, 100
            me.timer = 1800
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:take_damage(0)
            me:hit_spark()
            if battle.over() or me.hp <= 0 or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                obstacle.unregister(me)
                battle.effect(me.pos, PUFF_FX)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: SensorState
            local opp_side = bit32.bxor(me.alliance, 1)
            for _, opp in battle.alive_actors(opp_side) do
                local dx = (opp.panel_x - me.panel_x) * me.facing
                local dy = math.abs(opp.panel_y - me.panel_y)
                local match = if s.double_diag then (dx > 0 and (dy == 0 or dy == dx)) else (dx > 0 and dy == 0)
                if match and not opp:status("dead") then
                    if dy == 0 then
                        projectile.spawn(me, me.panel_x + me.facing, me.panel_y, {
                            variant = SENSOR_SHOT,
                            damage = me.damage,
                            z = 0x10_0000,
                        })
                    else
                        hitbox.spawn(me, {
                            panel_x = opp.panel_x,
                            panel_y = opp.panel_y,
                            element = 0,
                            z = 0x10_0000,
                            region = regions.single,
                            hit_effect = sparks.impact,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                    end
                    battle.play_sound(BLAST_SOUND)
                    c:set_region(nil)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            me.timer -= 1
            if me.timer <= 0 then
                c:set_region(nil)
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type SensorCtrlState = { bonus: number, double_diag: boolean }

local SENSOR_CTRL = new.kind {
    id = "field/sensor-controller",
    pool = "effect",
    state = { bonus = "u16", double_diag = "bool" },
    update = dimming_chips.phases {
        name = "Sensor",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local s = me.state :: SensorCtrlState
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local tx = (if user then user.panel_x else me.panel_x) + dir
                local ty = if user then user.panel_y else me.panel_y
                if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                    local o = battle.spawn(SENSOR_OBJ)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = me.alliance, me.flip
                        o:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                        o.run_while_dimmed = true
                        ;(o.state :: SensorState).double_diag = s.double_diag
                        obstacle.register(o, me.alliance, 1)
                    end
                end
                battle.play_sound(APPEAR_SOUND)
                me.timer = 20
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

-- =============================================================================
-- 6. Dimming Barrage Controller: Satelit1..3, RemoBit1..3, Clouds, Meteors, Summons!
-- =============================================================================
type BarrageCtrlState = {
    bonus: number,
    mode: number, -- 0=satelit, 1=remobit, 2=cloud, 3=meteor, 4=lavadrag, 5=godstone, 6=oldwood
    shots_left: number,
    interval: number,
    sub_region: number,
}

local BARRAGE_CTRL = new.kind {
    id = "field/barrage-controller",
    pool = "effect",
    state = {
        bonus = "u16",
        mode = "u8",
        shots_left = "u8",
        interval = "u8",
        sub_region = "u8",
    },
    update = dimming_chips.phases {
        name = "FieldBarrage",
        effect = function(me: Object)
            local s = me.state :: BarrageCtrlState
            if me.phase_init == 0 then
                me.timer = 4
                me.phase_init = 4
                return
            end
            if me.timer > 0 then
                me.timer -= 1
                if me.timer > 0 then
                    return
                end
            end
            if s.shots_left == 0 then
                dimming_chips.done(me)
                return
            end
            s.shots_left -= 1
            local word = dimming_chips.damage_plus(me, s.bonus)
            local dmg = bit32.band(word, 0xFFFF)
            local stam = bit32.rshift(word, 16)
            local tx, ty = random_enemy_panel(me.alliance, false)
            local opp = battle.player(bit32.bxor(me.alliance, 1))
            if (s.mode == 0 or s.mode == 1 or s.mode == 2) and opp and not opp:status("dead") then
                tx, ty = opp.panel_x, opp.panel_y
            end

            if s.mode == 0 then
                -- Satelit1..3: Elec ramming strike!
                hitbox.dim(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = 3,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.elec,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = dmg,
                    stamina = stam,
                    hit_mod = 3,
                })
                local cx, cy = field.center(tx, ty)
                local fx = battle.effect(Vec3.new(cx, cy, 0x10_0000), PARA_FX)
                if fx then
                    fx.run_while_dimmed = true
                end
                battle.play_sound(LIGHTNING_SOUND)
            elseif s.mode == 1 then
                -- RemoBit1..3: Elec paralyze strike!
                hitbox.dim(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = 3,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.elec,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = dmg,
                    stamina = stam,
                    hit_mod = 3,
                    status = statuses.paralyze_90,
                })
                local cx, cy = field.center(tx, ty)
                local fx = battle.effect(Vec3.new(cx, cy, 0), PARA_FX)
                if fx then
                    fx.run_while_dimmed = true
                end
                battle.play_sound(LIGHTNING_SOUND)
            elseif s.mode == 2 then
                -- LilCloud / MedCloud / BigCloud: Aqua rain!
                local reg = if s.sub_region == 2 then regions.plus elseif s.sub_region == 1 then regions.wide else regions.single
                hitbox.dim(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = 2,
                    z = 0,
                    region = reg,
                    hit_effect = sparks.aqua,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = dmg,
                    stamina = stam,
                    hit_mod = 3,
                })
                battle.region_effects(tx, ty, reg, me.alliance, PUFF_FX, 0)
                battle.play_sound(BUBBLE_SOUND)
            elseif s.mode == 3 or s.mode == 4 then
                -- Meteor9..18 / Meteors / LavaDrag: Fire impact!
                local reg = if s.mode == 4 then regions.wide else regions.single
                hitbox.dim(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = 1,
                    z = 0,
                    region = reg,
                    hit_effect = sparks.fire,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = dmg,
                    stamina = stam,
                    hit_mod = if s.shots_left == 0 then 3 else 1,
                })
                battle.region_effects(tx, ty, reg, me.alliance, BLAST_FX, 0)
                battle.play_sound(if s.mode == 4 then FLAME_SOUND else BLAST_SOUND)
            elseif s.mode == 5 then
                -- GodStone: Falling Break boulders!
                hitbox.dim(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = 0,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.breaking,
                    target = collision.hits_navis,
                    self_type = collision.thrown_break,
                    damage = dmg,
                    stamina = stam,
                    hit_mod = 3,
                })
                local cx, cy = field.center(tx, ty)
                local fx = battle.effect(Vec3.new(cx, cy, 0), PUFF_FX)
                if fx then
                    fx.run_while_dimmed = true
                end
                battle.play_sound(QUAKE_SOUND)
            else
                -- OldWood: Wood tower sweep across enemy area!
                local area = regions.other_area[me.alliance]
                hitbox.dim(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = 4,
                    z = 0,
                    region = area,
                    hit_effect = sparks.wood,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = dmg,
                    stamina = stam,
                    hit_mod = 3,
                })
                battle.region_effects(tx, ty, area, me.alliance, PUFF_FX, 0)
                battle.play_sound(QUAKE_SOUND)
            end

            me.timer = if s.shots_left == 0 then 20 else s.interval
        end,
    },
}

local function barrage_hook(mode: number, shots: number, interval: number, sub_region: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(BARRAGE_CTRL, user, spec, true)
        if o then
            local s = o.state :: BarrageCtrlState
            s.bonus = spec.bonus
            s.mode = mode
            s.shots_left = shots
            s.interval = interval
            s.sub_region = sub_region
        end
        return o
    end
end

-- =============================================================================
-- 7. Non-Dimming Geyser (103), Whirlpl (109), BlckHole (110)
-- =============================================================================
type ThrowTimer = { timer: number }

local GEYSER_ACTION = new.action {
    id = "geyser/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ThrowTimer)
        if me.step_init == 0 then
            me:set_animation(anims.BOMB_THROW)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 8 then
            battle.play_sound(THROW_SOUND)
        elseif s.timer == 18 then
            local lx = me.panel_x + me.facing * 3
            local ly = me.panel_y
            if field.valid(lx, ly) then
                local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local reg = if not field.solid(lx, ly) then regions.ring else regions.plus
                hitbox.spawn(me, {
                    panel_x = lx,
                    panel_y = ly,
                    element = 2, -- aqua
                    z = 0,
                    region = reg,
                    hit_effect = sparks.aqua,
                    target = collision.hits_navis,
                    self_type = collision.thrown,
                    damage = bit32.band(word, 0xFFFF),
                    stamina = bit32.rshift(word, 16),
                    hit_mod = 3,
                })
                battle.region_effects(lx, ly, reg, me.alliance, PUFF_FX, 0)
                battle.play_sound(BUBBLE_SOUND)
            end
        elseif s.timer >= 28 then
            me:exit_attack()
        end
    end,
}

local function make_vortex_pit_action(id: string, strong: boolean): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ThrowTimer)
            if me.step_init == 0 then
                me:set_animation(anims.BOMB_THROW)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 10 then
                battle.play_sound(WIND_SOUND)
                local lx = me.panel_x + me.facing * 3
                local ly = me.panel_y
                if field.valid(lx, ly) then
                    local opp_side = bit32.bxor(me.alliance, 1)
                    for _, opp in battle.alive_actors(opp_side) do
                        local near = if strong
                            then (math.abs(opp.panel_x - lx) <= 1 and math.abs(opp.panel_y - ly) <= 1)
                            else (opp.panel_x == lx and opp.panel_y == ly)
                        if near and opp.actor_type == "virus" then
                            opp:subtract_hp(opp.hp)
                        elseif near then
                            hitbox.spawn(me, {
                                panel_x = opp.panel_x,
                                panel_y = opp.panel_y,
                                element = 0,
                                z = 0,
                                region = regions.single,
                                hit_effect = sparks.heavy,
                                target = collision.hits_navis,
                                self_type = collision.attack,
                                damage = me.attack_damage + me.extra,
                                stamina = me.hit_param,
                                hit_mod = 3,
                                status = statuses.immobilize_60,
                            })
                        end
                    end
                    local cx, cy = field.center(lx, ly)
                    battle.effect(Vec3.new(cx, cy, 0), PUFF_FX)
                end
            elseif s.timer >= 24 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- Chip Definitions (30 chips)
-- =============================================================================
local guard: Chip = {
    action = GUARD_ACTION,
    codes = { "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 2,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local panlout1: Chip = {
    action = crack.action { id = "panlout1/action", panels = crack.ahead },
    codes = { "A", "B", "D", "L", "S", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 0,
    mb = 4,
    damage = 10,
    hit_param = 0,
    lockout = 10,
    flags = { "standard_library", "library" },
}

local panlout3: Chip = {
    action = crack.action { id = "panlout3/action", panels = crack.column },
    codes = { "C", "E", "N", "R", "Y", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 1,
    mb = 8,
    damage = 10,
    hit_param = 0,
    lockout = 10,
    flags = { "standard_library", "library" },
}

local lineout: Chip = {
    codes = { "F", "H", "J", "Q", "T", "*" },
    element = "fire",
    family = "break",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(LINEOUT_CTRL, user, spec)
        if o then
            (o.state :: { bonus: number }).bonus = spec.bonus
        end
        return o
    end,
}

local function timebom_hook(hp: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(TIMEBOM_CTRL, user, spec, true)
        if o then
            local s = o.state :: TimeBomCtrlState
            s.bonus = spec.bonus
            s.hp = hp
        end
        return o
    end
end

local timebom1: Chip = {
    codes = { "C", "G", "K", "M", "Z", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 0,
    mb = 32,
    damage = 70,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = timebom_hook(40),
}

local timebom2: Chip = {
    codes = { "F", "G", "K", "O", "Z", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 1,
    mb = 48,
    damage = 120,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = timebom_hook(60),
}

local timebom3: Chip = {
    codes = { "E", "G", "K", "P", "Z", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 2,
    mb = 64,
    damage = 200,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = timebom_hook(80),
}

local mine: Chip = {
    codes = { "L", "N", "R", "S", "V", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 3,
    mb = 12,
    damage = 300,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(MINE_CTRL, user, spec, true)
        if o then
            (o.state :: { bonus: number }).bonus = spec.bonus
        end
        return o
    end,
}

local frntsnsr: Chip = {
    codes = { "H", "M", "Q", "R", "T", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 3,
    mb = 14,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(SENSOR_CTRL, user, spec)
        if o then
            local s = o.state :: SensorCtrlState
            s.bonus = spec.bonus
            s.double_diag = false
        end
        return o
    end,
}

local dblsnsr: Chip = {
    codes = { "E", "J", "P", "W", "Y", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 3,
    mb = 24,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(SENSOR_CTRL, user, spec)
        if o then
            local s = o.state :: SensorCtrlState
            s.bonus = spec.bonus
            s.double_diag = true
        end
        return o
    end,
}

local satelit1: Chip = {
    codes = { "G", "O", "Q", "U", "W", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 0,
    mb = 20,
    damage = 60,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = barrage_hook(0, 1, 10, 0),
}

local satelit2: Chip = {
    codes = { "H", "J", "K", "P", "R", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = barrage_hook(0, 1, 10, 0),
}

local satelit3: Chip = {
    codes = { "L", "S", "T", "Y", "Z", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 28,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = barrage_hook(0, 1, 10, 0),
}

local remobit1: Chip = {
    codes = { "E", "G", "J", "K", "N", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 0,
    mb = 8,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = barrage_hook(1, 1, 12, 0),
}

local remobit2: Chip = {
    codes = { "B", "F", "I", "R", "U", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 1,
    mb = 16,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = barrage_hook(1, 2, 12, 0),
}

local remobit3: Chip = {
    codes = { "A", "L", "M", "T", "Y", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = barrage_hook(1, 3, 12, 0),
}

local lilcloud: Chip = {
    codes = { "C", "G", "I", "K", "N", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 0,
    mb = 16,
    damage = 70,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = barrage_hook(2, 1, 12, 0),
}

local medcloud: Chip = {
    codes = { "D", "H", "J", "L", "O", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 90,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = barrage_hook(2, 1, 12, 1),
}

local bigcloud: Chip = {
    codes = { "Q", "R", "T", "U", "W", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 110,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = barrage_hook(2, 1, 12, 2),
}

local meteor9: Chip = {
    codes = { "C", "E", "L", "S", "V", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 0,
    mb = 12,
    damage = 60,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = barrage_hook(3, 9, 5, 0),
}

local meteor12: Chip = {
    codes = { "A", "C", "F", "J", "W", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = barrage_hook(3, 12, 5, 0),
}

local meteor15: Chip = {
    codes = { "D", "G", "H", "R", "Z", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 2,
    mb = 48,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = barrage_hook(3, 15, 5, 0),
}

local meteor18: Chip = {
    codes = { "B", "G", "I", "K", "O", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 3,
    mb = 60,
    damage = 150,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = barrage_hook(3, 18, 4, 0),
}

local meteors: Chip = {
    codes = { "B", "H", "O", "R", "V", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 4,
    mb = 68,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = barrage_hook(3, 30, 3, 0),
}

local geyser: Chip = {
    action = GEYSER_ACTION,
    codes = { "A", "B", "D", "L", "S", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 3,
    mb = 40,
    damage = 200,
    hit_param = 0,
    lockout = 30,
    flags = { "has_damage", "standard_library", "library" },
}

local lavadrag: Chip = {
    codes = { "F", "G", "O", "R", "Y", "*" },
    element = "fire",
    family = "summon",
    class = "standard",
    rarity = 4,
    mb = 60,
    damage = 200,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = barrage_hook(4, 1, 16, 0),
}

local godstone: Chip = {
    codes = { "E", "I", "L", "Q", "U", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 4,
    mb = 60,
    damage = 150,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = barrage_hook(5, 6, 8, 0),
}

local oldwood: Chip = {
    codes = { "C", "M", "S", "T", "W", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 4,
    mb = 60,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = barrage_hook(6, 1, 16, 0),
}

local whirlpl: Chip = {
    action = make_vortex_pit_action("whirlpl/action", false),
    codes = { "A", "C", "E", "G", "I", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 20,
    damage = 10,
    hit_param = 0,
    lockout = 20,
    flags = { "standard_library", "library" },
}

local blckhole: Chip = {
    action = make_vortex_pit_action("blckhole/action", true),
    codes = { "B", "D", "F", "H", "J", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 30,
    damage = 10,
    hit_param = 0,
    lockout = 20,
    flags = { "standard_library", "library" },
}

return {
    guard = guard,
    panlout1 = panlout1,
    panlout3 = panlout3,
    lineout = lineout,
    timebom1 = timebom1,
    timebom2 = timebom2,
    timebom3 = timebom3,
    mine = mine,
    frntsnsr = frntsnsr,
    dblsnsr = dblsnsr,
    satelit1 = satelit1,
    satelit2 = satelit2,
    satelit3 = satelit3,
    remobit1 = remobit1,
    remobit2 = remobit2,
    remobit3 = remobit3,
    lilcloud = lilcloud,
    medcloud = medcloud,
    bigcloud = bigcloud,
    meteor9 = meteor9,
    meteor12 = meteor12,
    meteor15 = meteor15,
    meteor18 = meteor18,
    meteors = meteors,
    geyser = geyser,
    lavadrag = lavadrag,
    godstone = godstone,
    oldwood = oldwood,
    whirlpl = whirlpl,
    blckhole = blckhole,
}
