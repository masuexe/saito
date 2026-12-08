--!strict

local collision = require("../../rules/collision")
local dimming_chips = require("@exelib/dimming")
local regions = require("@exelib/regions")
local panels = require("@exelib/panels")
local SENSOR_SPRITE = asset.sprite("sensor") -- `"0c-32"`
local SENSOR_PULSE_SPRITE = asset.sprite("sensor-pulse") -- `"0c-33"`
local EXPLOSION_SPRITE = asset.sprite("explosion") -- `"14-00"` (`Atk7F` anim 1)
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local BLAST_SOUND = asset.sound("hit-bomb") -- SFX `0x76`
local FIZZLE_SHOT_SOUND = asset.sound("charge-shot") -- SFX `0x7F`
local FADE_SOUND = asset.sound("fade") -- SFX `0x93`

-- =============================================================================
-- 5. FrntSnsr (95) & DblSnsr (96) (`Dim2B` `0x080C65A8` -> `Atk7D` `0x080B6214`):
--    Class-1 `30`-HP `"0c-32"` obstacle (`3000`f, sight `"1c-33"`):
--    - `FrntSnsr` scans `(facing, 0)` straight ahead!
--    - `DblSnsr` scans ONLY the two 45° forward diagonals `(facing, -1)` & `(facing, +1)` (NOT `dy == 0`)!
-- =============================================================================

type SensorRayState = { dx: number, dy: number, step_t: number, life_t: number, spawned_next: boolean, hit_done: boolean }

local SENSOR_PULSE_KIND = new.kind {
    id = "field/sensor-pulse",
    pool = "effect",
    state = { dx = "i8", dy = "i8", step_t = "u8", life_t = "u8", spawned_next = "bool", hit_done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: SensorRayState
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

local SENSOR_WAVE_KIND: Kind
SENSOR_WAVE_KIND = new.kind {
    id = "field/sensor-wave",
    pool = "attack",
    state = { dx = "i8", dy = "i8", step_t = "u8", life_t = "u8", spawned_next = "bool", hit_done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: SensorRayState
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
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(BLAST_SOUND)
            s.step_t = 4
            s.life_t = 16
            s.spawned_next = false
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
                me:hit_spark()
                s.hit_done = true
                c:set_region(nil)
            end
            if battle.dimmed() then
                if not s.hit_done then
                    c:present()
                end
                return
            end
            if not s.spawned_next then
                s.step_t -= 1
                if s.step_t <= 0 then
                    s.spawned_next = true
                    local nx, ny = me.panel_x + s.dx, me.panel_y + s.dy
                    if field.valid(nx, ny) then
                        local w = battle.spawn(SENSOR_WAVE_KIND)
                        if w then
                            w.panel_x, w.panel_y = nx, ny
                            w.alliance, w.flip = me.alliance, me.flip
                            w.element = 0
                            w:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                            local ws = w.state :: SensorRayState
                            ws.dx, ws.dy = s.dx, s.dy
                        end
                    end
                end
            end
            s.life_t -= 1
            if s.life_t <= 0 then
                c:set_region(nil)
                me.visible = false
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

local function spawn_sensor_pulse(me: Object, dx: number, dy: number)
    local px, py = me.panel_x + dx, me.panel_y + dy
    if not field.valid(px, py) then
        return
    end
    local p = battle.spawn(SENSOR_PULSE_KIND)
    if p then
        p.panel_x, p.panel_y = px, py
        p.alliance, p.flip = me.alliance, me.flip
        local ps = p.state :: SensorRayState
        ps.dx, ps.dy = dx, dy
    end
end

local function spawn_sensor_wave(me: Object, dx: number, dy: number)
    local px, py = me.panel_x + dx, me.panel_y + dy
    if not field.valid(px, py) then
        return
    end
    local w = battle.spawn(SENSOR_WAVE_KIND)
    if w then
        w.panel_x, w.panel_y = px, py
        w.alliance, w.flip = me.alliance, me.flip
        w.element = 0
        w:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
        local ws = w.state :: SensorRayState
        ws.dx, ws.dy = dx, dy
    end
end

type SensorState = { double_diag: boolean, fire_delay: number, deploy_ticks: number }

local SENSOR_OBJ = new.kind {
    id = "field/sensor",
    pool = "attack",
    state = { double_diag = "bool", fire_delay = "u8", deploy_ticks = "u8" },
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
            sp:load(SENSOR_SPRITE)
            sp.shadow = "ground"
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 30, 30
            me.timer = 3000
            local s = me.state :: SensorState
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
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            if me:take_damage(0) < 0 then
                me.hp = 0
            end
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
            if s.deploy_ticks > 0 then
                s.deploy_ticks -= 1
                if s.deploy_ticks == 0 then
                    me.anim, me.anim_loaded = if s.double_diag then 2 else 1, 0xFF
                    c:set_region(regions.single)
                    c:present()
                end
                me:update_sprite()
                return
            end
            if s.fire_delay > 0 then
                me.sprite.white = true
                s.fire_delay -= 1
                if s.fire_delay == 0 then
                    if not s.double_diag then
                        spawn_sensor_wave(me, me.facing, 0)
                    else
                        spawn_sensor_wave(me, me.facing, -1)
                        spawn_sensor_wave(me, me.facing, 1)
                    end
                    c:set_region(nil)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                c:present()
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
            local opp_side = bit32.bxor(me.alliance, 1)
            for _, opp in battle.alive_actors(opp_side) do
                local dx = (opp.panel_x - me.panel_x) * me.facing
                local dy = math.abs(opp.panel_y - me.panel_y)
                -- AE2E `0x080B6404`: DblSnsr scans ONLY 45° forward diagonals (`dx > 0 and dy == dx`)!
                local match = if s.double_diag then (dx > 0 and dy == dx) else (dx > 0 and dy == 0)
                if match and not opp:status("dead") then
                    me.sprite.white = true
                    s.fire_delay = 8
                    c:present()
                    me:update_sprite()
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
                if field.valid(tx, ty) and field.check(tx, ty, panels.SOLID, panels.OCCUPIED) then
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
