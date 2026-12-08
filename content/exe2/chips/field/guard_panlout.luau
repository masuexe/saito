--!strict

local collision = require("../../rules/collision")
local crack = require("../../lib/crack")
local dimming_chips = require("@exelib/dimming")
local guard_lib = require("../../lib/guard")
local regions = require("@exelib/regions")
local shield = require("../../objects/shield")
local sparks = require("../../lib/sparks")
local panels = require("@exelib/panels")
local SHOCKWAVE_SPRITE = asset.sprite("shockwave") -- `"10-00"`
local LINEOUT_SPRITE = asset.sprite("lineout") -- `"04-16"`
local EXPLOSION_SPRITE = asset.sprite("explosion") -- `"14-00"` (`Atk7F` anim 1)
local BLAST_FX = new.effect { sprite = EXPLOSION_SPRITE, anim = 0, palette = 0, steps = 29 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local SHOCKWAVE_SOUND = asset.sound("shockwave") -- SFX `0x7A`
local GUARD_WAVE_SOUND = asset.sound("guard-wave") -- SFX `0x8E`
local BLAST_SOUND = asset.sound("hit-bomb") -- SFX `0x76`
local STONE_BREAK_SOUND = asset.sound("stone-break") -- SFX `0x95`
local FIZZLE_SHOT_SOUND = asset.sound("charge-shot") -- SFX `0x7F`
local LINEOUT_HOP_SOUND = asset.sound("lineout-hop") -- SFX `0xF3`
local TRANSFORM_SOUND = asset.sound("appear") -- SFX `0x92`

-- =============================================================================
-- 1. Guard (Chip 111, `0x080873CA` `sub=0`):
--    `26`f `"0c-03"` shield (`SFX 0x8C`); when hit while `(x+facing, y)` is solid,
--    launches `40`-dmg `"10-00"` shockwave (`5`f/panel, `SFX 0x8E`, `60`f recovery)!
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
            if not s.spawned_next and s.tick >= 5 then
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
            if s.tick >= 12 then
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
    counter_lockout = 60,
    counter = function(me: Object, x: number, y: number, _damage: number)
        if field.valid(x, y) and field.solid(x, y) then
            battle.play_sound(GUARD_WAVE_SOUND)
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
-- 2. LineOut (Chip 115, `Dim08` `0x080C3AAC` -> `Atk32` `0x080AB8F4`):
--    Class-1 `40`-HP `"04-16"` bomber obstacle (`6000`f) at `(mm.x + facing, mm.y)`;
--    in real-time hops forward (`20`f arc `SFX 0xF3`, `30`f pause), dealing `40` Heat contact dmg
--    and breaking unoccupied solid panels (`field.break_empty`, `SFX 0x95`)!
-- =============================================================================
type LineOutObjState = { hopping: boolean, tick: number, start_x_pos: number, atk_dmg: number }

local LINEOUT_OBJ = new.kind {
    id = "field/lineout-bomber",
    pool = "attack",
    state = { hopping = "bool", tick = "u8", start_x_pos = "i32", atk_dmg = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: LineOutObjState
            me.visible = true
            local sp = me.sprite
            sp:load(LINEOUT_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 40, 40
            me.timer = 6000
            s.hopping = false
            s.tick = 15
            s.atk_dmg = me.damage
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.attack_object, collision.everything, 3)
            me.collision:set_hit_effect(sparks.fire)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            local raw_flags = c.hit_flags
            if me:take_damage(0) < 0 then
                me.hp = 0
            end
            me:hit_spark()
            if battle.over() or me.hp <= 0 then
                c:set_region(nil)
                obstacle.unregister(me)
                battle.effect(me.pos, PUFF_FX)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if bit32.btest(raw_flags, 0x3F800000) then
                c:set_region(nil)
                obstacle.unregister(me)
                battle.effect(me.pos, BLAST_FX)
                battle.play_sound(BLAST_SOUND)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: LineOutObjState
            if not s.hopping then
                if not field.solid(me.panel_x, me.panel_y) then
                    c:set_region(nil)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                s.tick -= 1
                if s.tick == 0 then
                    if field.break_empty(me.panel_x, me.panel_y) then
                        battle.play_sound(STONE_BREAK_SOUND)
                    end
                    local nx = me.panel_x + me.facing
                    if not field.valid(nx, me.panel_y) then
                        c:set_region(nil)
                        obstacle.unregister(me)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    s.hopping = true
                    s.tick = 0
                    s.start_x_pos = me.pos.x
                    me.future_panel_x = nx
                    battle.play_sound(LINEOUT_HOP_SOUND)
                end
            else
                s.tick += 1
                local dx_step = 2 * me.facing -- 20f * 2 px/f = 40 px (1 panel)
                local arc_z = (100 - (s.tick - 10) * (s.tick - 10)) * 0x2000
                me.pos = Vec3.new(int.i32(s.start_x_pos + s.tick * dx_step * 0x10000), me.pos.y, math.max(0, arc_z))
                if s.tick >= 20 then
                    me.panel_x = me.panel_x + me.facing
                    me.future_panel_x = me.panel_x
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                    c.panel_x = me.panel_x
                    if not field.solid(me.panel_x, me.panel_y) then
                        c:set_region(nil)
                        obstacle.unregister(me)
                        battle.effect(me.pos, PUFF_FX)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    s.hopping = false
                    s.tick = 30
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

local LINEOUT_CTRL = new.kind {
    id = "field/lineout-controller",
    pool = "effect",
    state = { bonus = "u16" },
    update = dimming_chips.phases {
        name = "LineOut",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local s = me.state :: { bonus: number }
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local sx = (if user then user.panel_x else me.panel_x) + dir
                local ry = if user then user.panel_y else me.panel_y
                if field.valid(sx, ry) and field.check(sx, ry, panels.SOLID, panels.OCCUPIED) then
                    local o = battle.spawn(LINEOUT_OBJ)
                    if o then
                        o.panel_x, o.panel_y = sx, ry
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = 1 -- fire
                        o:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                        o.run_while_dimmed = true
                        obstacle.register(o, me.alliance, 1)
                    end
                    battle.play_sound(TRANSFORM_SOUND)
                else
                    battle.play_sound(FIZZLE_SHOT_SOUND)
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

return {
    guard = guard,
    panlout1 = panlout1,
    panlout3 = panlout3,
    lineout = lineout,
}
