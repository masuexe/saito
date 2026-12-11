--!strict

local collision = require("../../rules/collision")
local dimming_chips = require("@exelib/dimming")
local poltrgst = require("../../lib/poltrgst")
local regions = require("@exelib/regions")
local panels = require("@exelib/panels")
local SENSOR_SPRITE = asset.sprite("sensor") -- `"0c-32"`
local SENSOR_PULSE_SPRITE = asset.sprite("sensor-pulse") -- `"0c-33"`
local EXPLOSION_SPRITE = asset.sprite("explosion") -- `"14-00"` (`Atk7F` anim 1, `BLAST_FX` anim 0)
local BLAST_FX = new.effect { sprite = EXPLOSION_SPRITE, anim = 0, palette = 0, steps = 29 }
local BLAST_SOUND = asset.sound("hit-bomb") -- SFX `0x76`
local FADE_SOUND = asset.sound("fade") -- SFX `0x93`

-- =============================================================================
-- 5. FrntSnsr (95) & DblSnsr (96) (`Dim2B` `0x080C65A8` -> `Atk7D` `0x080B6214` -> `Atk7F` `0x080B6598`):
--    Class-1 `30`-HP `"0c-32"` obstacle (`3000`f, Poltrgst-eligible, sight `"0c-33"`):
--    - `Dim2B` holds dimming `60`f, unconditionally evicts Class-1 and spawns `Atk7D` (`SFX 0x93`).
--    - `Atk7D` deploys (`14`f `anim 0`) during dimming; explodes (`SFX 0x76` + `BLAST_FX`) if invalid/hole/occupied.
--    - `FrntSnsr` scans `(facing, 0)` straight ahead; `DblSnsr` scans ONLY 45° forward diagonals `(facing, ±1)`
--      for opposing actors AND neutral/opposing obstacles on any panel owner.
--    - On trigger: immediately plays `SFX 0x76`, clears collision during `8`f solid-white flash, spawns 1 or 2
--      advancing `Atk7F` waves (`8`f/panel horizontal, `14-00 anim 1`, `SFX 0x76`, no hit spark), and explodes.
-- =============================================================================

type SensorPulseState = { dx: number, dy: number, step_t: number }

local SENSOR_PULSE_KIND = new.kind {
    id = "field/sensor-pulse",
    pool = "effect",
    state = { dx = "i8", dy = "i8", step_t = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: SensorPulseState
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SENSOR_PULSE_SPRITE)
            sp.shadow = "with_sprite"
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.step_t = 4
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
            s.step_t -= 1
            if s.step_t <= 0 then
                s.step_t = 4
                me.panel_x += s.dx
                me.panel_y += s.dy
                if not field.valid(me.panel_x, me.panel_y) then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type SensorWaveState = { step_t: number, hit_done: boolean }

local SENSOR_WAVE_KIND = new.kind {
    id = "field/sensor-wave",
    pool = "attack",
    state = { step_t = "u8", hit_done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: SensorWaveState
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(EXPLOSION_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(nil)
            me.collision.panel_x, me.collision.panel_y = me.panel_x, me.panel_y
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(BLAST_SOUND)
            s.step_t = 8
            s.hit_done = false
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if not s.hit_done and c.hit_flags ~= 0 then
                s.hit_done = true
                c:set_region(nil)
            end
            if battle.dimmed() then
                if not s.hit_done then
                    c:present()
                end
                return
            end
            s.step_t -= 1
            if s.step_t <= 0 then
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me.anim, me.anim_loaded = 1, 0xFF
                s.step_t = 8
                s.hit_done = false
                c.panel_x, c.panel_y = me.panel_x, me.panel_y
                c:set_region(regions.single)
                battle.play_sound(BLAST_SOUND)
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

local function spawn_sensor_pulse(me: Object, dx: number, dy: number)
    if not field.valid(me.panel_x, me.panel_y) then
        return
    end
    local p = battle.spawn(SENSOR_PULSE_KIND)
    if p then
        p.panel_x, p.panel_y = me.panel_x, me.panel_y
        p.alliance, p.flip = me.alliance, me.flip
        local ps = p.state :: SensorPulseState
        ps.dx, ps.dy = dx, dy
    end
end

local function spawn_sensor_wave(me: Object, px: number, py: number)
    if not field.valid(px, py) then
        return
    end
    local w = battle.spawn(SENSOR_WAVE_KIND)
    if w then
        w.panel_x, w.panel_y = px, py
        w.alliance, w.flip = me.alliance, me.flip
        w.element = 0
        w:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
    end
end

local function sensor_ray_has_target(me: Object, dx: number, dy: number, mask: number): boolean
    local px, py = me.panel_x + dx, me.panel_y + dy
    while field.valid(px, py) do
        if bit32.btest(field.flags(px, py), mask) then
            return true
        end
        px += dx
        py += dy
    end
    return false
end

local function sensor_destroy(me: Object, _s: any?)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    obstacle.unregister(me)
    battle.play_sound(BLAST_SOUND)
    local fx = battle.effect(me.pos, BLAST_FX)
    if fx and battle.dimmed() then
        fx.run_while_dimmed = true
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

type SensorState = poltrgst.PoltrgstState & { double_diag: boolean, fire_delay: number, deploy_ticks: number }

local SENSOR_OBJ = new.kind {
    id = "field/sensor",
    pool = "attack",
    state = poltrgst.mixin({ double_diag = "bool", fire_delay = "u8", deploy_ticks = "u8" }),
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: SensorState
        if l == "init" then
            if battle.over() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SENSOR_SPRITE)
            sp.shadow = "ground"
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 30, 30
            me.timer = 3000
            me.run_while_dimmed = true
            s.fire_delay = 0
            s.deploy_ticks = 14
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision.self_damage = 0
            me.collision:set_region(nil)
            me:set_lifecycle("update")
            if battle.dimmed() then
                me:update_sprite_while_dimmed()
            else
                me:update_sprite()
            end
        elseif l == "update" then
            if poltrgst.step(me, s, s.deploy_ticks == 0 and s.fire_delay == 0, sensor_destroy) then
                if me.lifecycle == "update" then
                    if battle.dimmed() then
                        me:update_sprite_while_dimmed()
                    else
                        me:update_sprite()
                    end
                end
                return
            end
            local c = me.collision
            c:remove()
            me.sprite.white = false
            if battle.over() then
                c:set_region(nil)
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.deploy_ticks > 0 then
                if me.hp <= 0 then
                    sensor_destroy(me)
                    return
                end
                s.deploy_ticks -= 1
                if s.deploy_ticks == 0 then
                    if field.valid(me.panel_x, me.panel_y) and field.check(me.panel_x, me.panel_y, panels.SOLID, panels.OCCUPIED) then
                        me.anim, me.anim_loaded = if s.double_diag then 2 else 1, 0xFF
                        c.panel_x, c.panel_y = me.panel_x, me.panel_y
                        c:set_region(regions.single)
                        c:present()
                    else
                        sensor_destroy(me)
                        return
                    end
                end
                if battle.dimmed() then
                    me:update_sprite_while_dimmed()
                else
                    me:update_sprite()
                end
                return
            end
            if s.fire_delay == 0 then
                local raw_flags = c.hit_flags
                if me:take_damage(0) < 0 then
                    me.hp = 0
                end
                me:hit_spark()
                -- Break (`0x02`), actor/obstacle overlap (`0x3F80_0000`), or hole instant-kills (`hp = 0`).
                if bit32.btest(raw_flags, 0x3F80_0002) or not field.solid(me.panel_x, me.panel_y) then
                    me.hp = 0
                end
            end
            if me.hp <= 0 then
                sensor_destroy(me)
                return
            end
            if battle.dimmed() then
                if s.fire_delay == 0 then
                    c:present()
                end
                return
            end
            if s.fire_delay > 0 then
                me.visible = true
                me.sprite.white = true
                s.fire_delay -= 1
                if s.fire_delay == 0 then
                    if not s.double_diag then
                        spawn_sensor_wave(me, me.panel_x + me.facing, me.panel_y)
                    else
                        spawn_sensor_wave(me, me.panel_x + me.facing, me.panel_y - 1)
                        spawn_sensor_wave(me, me.panel_x + me.facing, me.panel_y + 1)
                    end
                    sensor_destroy(me)
                    return
                end
                me:update_sprite()
                return
            end
            if me.timer % 24 == 0 then
                if not s.double_diag then
                    spawn_sensor_pulse(me, me.facing, 0)
                else
                    spawn_sensor_pulse(me, me.facing, -1)
                    spawn_sensor_pulse(me, me.facing, 1)
                end
            end
            -- Scan BOTH opposing actors AND neutral/opposing obstacles on any panel owner.
            local scan_mask = if me.alliance == 0 then 0x1580_0000 else 0x2A80_0000
            local triggered = if s.double_diag
                then sensor_ray_has_target(me, me.facing, -1, scan_mask)
                    or sensor_ray_has_target(me, me.facing, 1, scan_mask)
                else sensor_ray_has_target(me, me.facing, 0, scan_mask)
            if triggered then
                battle.play_sound(BLAST_SOUND)
                c:set_region(nil)
                me.visible = true
                me.sprite.white = true
                s.fire_delay = 8
                me:update_sprite()
                return
            end
            me.timer -= 1
            if me.timer <= 0 then
                sensor_destroy(me)
                return
            end
            me.visible = not (me.timer <= 180 and bit32.btest(me.timer, 2))
            c:present()
            me:update_sprite()
        else
            poltrgst.cleanup(s)
            obstacle.unregister(me)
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
                local o = battle.spawn(SENSOR_OBJ)
                if o then
                    o.panel_x, o.panel_y = tx, ty
                    o.alliance, o.flip = me.alliance, me.flip
                    o:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                    o.run_while_dimmed = true
                    ;(o.state :: SensorState).double_diag = s.double_diag
                    obstacle.register(o, me.alliance, 1)
                end
                battle.play_sound(FADE_SOUND)
                me.timer = 60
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

return {
    frntsnsr = frntsnsr,
    dblsnsr = dblsnsr,
}
