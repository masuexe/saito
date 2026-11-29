--!strict
-- EXE3 Electric Chips: Sensor1-3 (0x065..0x067) and Plasma1-3 (0x05D..0x05F).

local anims = require("../lib/anims")
local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")

local HIT_SPARKS = asset.sprite("hit-sparks")
local SENSOR_SPRITE = asset.sprite("sensor")
local SENSOR_BEAM_SPRITE = asset.sprite("sensor-beam")
local PLASMA_SPRITE = asset.sprite("plasma")
local PLASMA_SPARK_SPRITE = asset.sprite("plasma-spark")
local ELEC_FX = new.effect { sprite = HIT_SPARKS, anim = 4, palette = 0, steps = 14 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 12 }
local PLASMA_OUT_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 4, palette = 0, steps = 4 }
local PLASMA_IN_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 5, palette = 0, steps = 4 }
local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 }
local APPEAR_SOUND = asset.sound("appear")
local SENSOR_BEAM_SOUND = asset.sound("sensor-beam")
local PLASMA_SPARK_SOUND = asset.sound("plasma-spark")
local BLAST_SOUND = asset.sound("hit-bomb")

local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x0F880080

-- =============================================================================
-- Sensor1 / Sensor2 / Sensor3 (A6BE Dim 62 0x080FCF60 -> AtkObj 0x83 0x080E7664):
--   - Destructible obstacle (HP 40 / 60 / 80, lifetime 600t, `04-16` pal 0/3/6, class 1).
--   - Placement requires solid unoccupied panel ahead (fails with puff otherwise).
--   - Sensor1 scans straight (`dy = 0`); Sensor2 & Sensor3 scan DIAGONALLY
--     (`y=1 -> dy=+1`, `y=2 -> dy=0`, `y=3 -> dy=-1`, ROM 0x080E76A6..BC).
--   - Propagating 64t electric beam (`10-46`, SFX `0x8D`, `hit_mod = 0`, Paralyze).
--   - Sensor3 re-arms after firing (64t beam + 60t cooldown) instead of despawning!
-- =============================================================================
local SENSOR_HP: { number } = { 40, 60, 80 }

local function sensor_dy(tier: number, py: number): number
    if tier < 2 then
        return 0
    end
    if py == 1 then
        return 1
    elseif py == 3 then
        return -1
    end
    return 0
end

type SensorBeamState = {
    dy: number,
    ticks: number,
}

local SENSOR_BEAM_KIND = new.kind {
    id = "elec/sensor-beam",
    pool = "attack",
    state = { dy = "i8", ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(SENSOR_BEAM_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            ;(me.state :: SensorBeamState).ticks = 64
            battle.play_sound(SENSOR_BEAM_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: SensorBeamState
            local elapsed = 64 - s.ticks
            if elapsed % 16 == 0 and elapsed > 0 then
                battle.play_sound(SENSOR_BEAM_SOUND)
            end
            -- Emit beam hitboxes along the scanned ray every 4 ticks with hit_mod=0 + Paralyze.
            if elapsed % 4 == 0 then
                local px, py = me.panel_x, me.panel_y
                local max_steps = math.min(6, (elapsed // 4) + 1)
                for _ = 1, max_steps do
                    if not field.valid(px, py) then
                        break
                    end
                    battle.hitbox(me, {
                        panel_x = px,
                        panel_y = py,
                        element = 3,
                        z = 0x10_0000,
                        region = regions.single,
                        hit_effect = sparks.elec,
                        target = collision.hits_navis,
                        self_type = collision.piercing,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 0,
                        status = statuses.paralyze,
                    })
                    if elapsed % 12 == 0 then
                        local cx, cy = field.center(px, py)
                        battle.effect(Vec3.new(cx, cy, 0x10_0000), ELEC_FX)
                    end
                    px += me.facing
                    py += s.dy
                end
            end
            s.ticks -= 1
            if s.ticks <= 0 then
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type SensorState = { tier: number, cooldown: number, firing: number }

local function sensor_destroy(me: Object)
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

local SENSOR_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = sensor_destroy,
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
        local s = me.state :: SensorState
        if s.firing > 0 then
            s.firing -= 1
            if s.firing == 0 then
                if s.tier < 3 then
                    me:set_action(2)
                    return
                end
                -- Sensor3 re-arms after 60t cooldown!
                s.cooldown = 60
            end
            return
        end
        if s.cooldown > 0 then
            s.cooldown -= 1
            return
        end
        local dy = sensor_dy(s.tier, me.panel_y)
        local opp_side = bit32.bxor(me.alliance, 1)
        local triggered = false
        local sx, sy = me.panel_x + me.facing, me.panel_y + dy
        while field.valid(sx, sy) do
            for _, opp in battle.alive_actors(opp_side) do
                if opp.panel_x == sx and opp.panel_y == sy then
                    triggered = true
                    break
                end
            end
            if triggered then
                break
            end
            sx += me.facing
            sy += dy
        end
        if triggered then
            local bx, by = me.panel_x + me.facing, me.panel_y + dy
            if field.valid(bx, by) then
                local beam = battle.spawn(SENSOR_BEAM_KIND)
                if beam then
                    beam.panel_x, beam.panel_y = bx, by
                    beam.alliance, beam.flip = me.alliance, me.flip
                    beam.element = 3
                    beam:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    ;(beam.state :: SensorBeamState).dy = dy
                end
            end
            s.firing = 64
        end
    end,
}

local SENSOR_KIND = new.kind {
    id = "elec/sensor-turret",
    pool = "attack",
    state = { tier = "u8", cooldown = "u8", firing = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: SensorState
            local hp = SENSOR_HP[s.tier] or 40
            me.visible = true
            local sprite = me.sprite
            sprite:load(SENSOR_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = math.max(0, s.tier - 1) * 3
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = hp, hp
            me.timer = 600
            s.cooldown = 0
            s.firing = 0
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
                local fn = SENSOR_ACTIONS[a]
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

type SensorCtrlState = { tier: number }

local SENSOR_CTRL = new.kind {
    id = "elec/sensor-controller",
    pool = "effect",
    state = { tier = "u8" },
    update = dimming_chips.phases {
        name = "Sensor",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local user = me.related1
                local s = me.state :: SensorCtrlState
                if user then
                    local tx = user.panel_x + user.facing
                    local ty = user.panel_y
                    if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                        local o = battle.spawn(SENSOR_KIND)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance, o.flip = user.alliance, user.flip
                            o.element = 3
                            o.run_while_dimmed = true
                            o:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            ;(o.state :: SensorState).tier = s.tier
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

local function sensor_hook(tier: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(SENSOR_CTRL, user, spec)
        if o then
            local st = o.state :: SensorCtrlState
            st.tier = tier
        end
        return o
    end
end

-- =============================================================================
-- Plasma1 / Plasma2 / Plasma3 (A6BE 0x080B2AD4, 0x080D938E, 0x080D9288):
-- Places a Class-1 EleBall obstacle (`04-23`, palette 0/1/2, HP 10/30/50, Null body,
-- `shadow = "ground"`, immediate `anim 1`) 1 panel ahead.
-- After 40 ticks, fires rotating opposite pairs of electric sparks (`10-07` `anim 1`,
-- `shadow = "with_sprite"`, `pos.z = 0`, 15t persistent single-hit collision + panel
-- highlight, including visual off-grid border sparks) on the 8 surrounding panels
-- (`12x/15t`, `15x/12t`, `22x/8t`).
-- =============================================================================
local PLASMA_OFFSETS = {
    { 0, -1 },
    { -1, -1 },
    { -1, 0 },
    { -1, 1 },
}

type PlasmaSparkState = { life: number }

local PLASMA_SPARK_KIND = new.kind {
    id = "elec/plasma-spark",
    pool = "attack",
    state = { life = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(PLASMA_SPARK_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            local p = me.pos
            me.pos = Vec3.new(p.x, p.y, 0)
            ;(me.state :: PlasmaSparkState).life = 14
            if field.valid(me.panel_x, me.panel_y) and me:create_collision() then
                me:setup_collision(collision.attack, collision.hits_navis, 1)
                me.collision:set_region(regions.single)
                me.collision:present()
                field.highlight(me.panel_x, me.panel_y)
            end
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if me.has_collision then
                local c = me.collision
                c:remove()
                if c.hit_flags ~= 0 then
                    c:set_region(nil)
                end
            end
            if battle.over() then
                if me.has_collision then
                    me.collision:set_region(nil)
                end
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: PlasmaSparkState
            if s.life <= 0 then
                if me.has_collision then
                    me.collision:set_region(nil)
                end
                me:set_lifecycle("destroy")
                return
            end
            s.life -= 1
            if me.has_collision then
                if me.collision.region ~= nil then
                    field.highlight(me.panel_x, me.panel_y)
                end
                me.collision:present()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type PlasmaState = { tier: number, hp: number, timer: number, interval: number, remaining: number, step: number }

local function spawn_plasma_spark(owner: Object, px: number, py: number)
    if px < 0 or px > 7 or py < 0 or py > 4 then
        return
    end
    local o = battle.spawn(PLASMA_SPARK_KIND)
    if o then
        o.panel_x, o.panel_y = px, py
        o.alliance, o.flip = owner.alliance, owner.flip
        o.element = 3
        o:set_damage_word(int.u32(bit32.bor(owner.damage, bit32.lshift(owner.stamina, 16))))
    end
end

local function plasma_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    if me.hp == 0 then
        battle.play_sound(BLAST_SOUND)
        battle.effect(Vec3.new(me.pos.x, me.pos.y, 0), BLAST_FX)
    else
        battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x1E_0000), PLASMA_OUT_FX)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local PLASMA_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
        me.anim, me.anim_loaded = 1, 0xFF
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = plasma_destroy,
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
        local s = me.state :: PlasmaState
        if s.timer > 0 then
            s.timer -= 1
        end
        if s.timer == 0 then
            local pair = PLASMA_OFFSETS[(s.step % 4) + 1]
            local dx = pair[1] * me.facing
            local dy = pair[2]
            spawn_plasma_spark(me, me.panel_x + dx, me.panel_y + dy)
            spawn_plasma_spark(me, me.panel_x - dx, me.panel_y - dy)
            battle.play_sound(PLASMA_SPARK_SOUND)
            s.remaining -= 1
            if s.remaining == 0 then
                me:set_action(2)
                return
            end
            s.step = (s.step + 1) % 4
            s.timer = s.interval
        end
    end,
}

local PLASMA_KIND = new.kind {
    id = "elec/plasma-ball",
    pool = "attack",
    state = { tier = "u8", hp = "u16", timer = "u16", interval = "u8", remaining = "u8", step = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
                me:set_coordinates_from_panel()
                battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x1E_0000), PLASMA_OUT_FX)
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: PlasmaState
            me.visible = true
            local sprite = me.sprite
            sprite:load(PLASMA_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = s.tier
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp = s.hp
            me.max_hp = s.hp
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(regions.single)
            me.collision:present()
            s.timer = 40
            s.step = 0
            me:set_action(obstacle.action_byte(me, 8))
            battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x1E_0000), PLASMA_IN_FX)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me)
            me:hit_spark()
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = PLASMA_ACTIONS[a]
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

type PlasmaActState = { timer: number }

local function make_plasma_action(id: string, tier: number, hp: number, pulses: number, interval: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: PlasmaActState)
            if me.step_init == 0 then
                me:set_animation(anims.FLAMETHROWER)
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
            elseif s.timer == 1 then
                local tx = me.panel_x + me.facing
                local ty = me.panel_y
                if field.valid(tx, ty) then
                    local o = battle.spawn(PLASMA_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = 0
                        local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                        o:set_damage_word(dmg)
                        local ps = o.state :: PlasmaState
                        ps.tier = tier
                        ps.hp = hp
                        ps.remaining = pulses
                        ps.interval = interval
                        obstacle.register(o, me.alliance, 1)
                    end
                    battle.play_sound(APPEAR_SOUND)
                end
            end
            s.timer += 1
            if s.timer >= 16 then
                me:exit_attack()
            end
        end,
    }
end

local sensor1: Chip = {
    codes = { "C", "K", "L", "O", "P" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 62,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = sensor_hook(1),
}

local sensor2: Chip = {
    codes = { "A", "G", "H", "N", "S" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 70,
    damage = 130,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = sensor_hook(2),
}

local sensor3: Chip = {
    codes = { "B", "E", "J", "O", "P" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 72,
    damage = 130,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = sensor_hook(3),
}

local plasma1: Chip = {
    action = make_plasma_action("plasma1/action", 0, 10, 12, 15),
    codes = { "B", "D", "J", "R", "T" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 0,
    mb = 14,
    damage = 30,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local plasma2: Chip = {
    action = make_plasma_action("plasma2/action", 1, 30, 15, 12),
    codes = { "A", "G", "K", "M", "Q" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 1,
    mb = 26,
    damage = 60,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local plasma3: Chip = {
    action = make_plasma_action("plasma3/action", 2, 50, 22, 8),
    codes = { "F", "I", "N", "P", "S" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 34,
    damage = 90,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

return {
    sensor1 = sensor1,
    sensor2 = sensor2,
    sensor3 = sensor3,
    plasma1 = plasma1,
    plasma2 = plasma2,
    plasma3 = plasma3,
}
