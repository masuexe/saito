--!strict
-- Controller 3 throws AF (IceMan), AA and A8 (NapalmMan). They share
-- 080011D2 and integrate before applying gravity. The flight time does
-- not include the tick that resolves the landing.
local trajectory = require("../lib/trajectory")
local warning = require("./warning")
local regions = require("@exelib/regions")
local panels = require("@exelib/panels")
local order = require("@exelib/order")
local collision = require("../rules/collision")
local sparks = require("../lib/sparks")

local napalm = asset.sprite("napalm-bomb")
local ice = asset.sprite("bomb")
local frozen = asset.sprite("ice-pillar")
local flame = asset.sprite("bomb-flame")
local fire = new.effect { sprite = asset.sprite("napalm-fire"), anim = 0, palette = 0, steps = 28 }
local puff = new.effect { sprite = asset.sprite("puff"), anim = 2, palette = 0, steps = 4 }
local blast = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 }
local hit = new.effect { sprite = asset.sprite("hit-sparks"), anim = 2, palette = 0, steps = 18 }
local crash = asset.sound("wood-tower")
local freeze = asset.sound("blizzard")
local ignite = asset.sound("bomb-flame")
local explode = asset.sound("hit-bomb-1")
local burst = asset.sound("heat-burst")
local cannon = asset.sound("cannon")

-- B0 (080A9988) stays after contact and freezes the panel on expiry.
-- 0A (080958F0) attacks until contact or its 60-count expires.
local function pillar(id: string, cold: boolean): Kind
    return new.kind {
        id = id,
        pool = "attack",
        update = function(me: Object)
            if me.lifecycle == "init" then
                me:set_coordinates_from_panel()
                if cold then me.pos = Vec3.new(me.pos.x, me.pos.y + 0x1_0000, 0) end
                me.sprite:load(if cold then frozen else flame)
                me.sprite.shadow = "with_sprite"
                me.anim, me.anim_loaded = 0, 0xFF
                me.visible = true
                if not me:create_collision() then
                    me:free()
                    return
                end
                me:setup_collision(if cold then collision.thrown else collision.attack, collision.hits_navis, 3)
                me.collision:set_hit_effect(if cold then sparks.aqua else sparks.fire)
                me.timer = if cold then 24 else 60
                me:set_lifecycle("update")
                if cold then
                    me.collision:present()
                    me:update_sprite()
                    return
                end
                battle.play_sound(ignite)
            elseif me.lifecycle ~= "update" then
                me:destroy()
                return
            end
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or me.timer == 0 or (not cold and c.hit_flags ~= 0) then
                if cold and me.timer == 0 and not battle.over() then
                    field.set_type(me.panel_x, me.panel_y, "ice")
                    battle.play_sound(freeze)
                end
                c:set_region(nil)
                if not cold then me.visible = false end
                me:set_lifecycle("destroy")
            else
                me.timer -= 1
                if c.hit_flags ~= 0 then c:set_region(nil) end
                c:present()
            end
            me:update_sprite()
        end,
    }
end

local pillar_ice = pillar("operator/ice-pillar", true)
local pillar_fire = pillar("operator/bomb-flame", false)
local function raise(me: Object, kind: Kind, y: number)
    if not field.valid(me.panel_x, y) or not field.solid(me.panel_x, y) then return end
    local o = battle.spawn(kind)
    if o then
        o.alliance, o.element = me.alliance, me.element
        o.panel_x, o.panel_y = me.panel_x, y
        o:set_damage_word(bit32.bor(me.damage, bit32.lshift(me.stamina, 16)))
    end
end

type State = { x: number, y: number, burning: {number}, count: number }

-- 080A8E62 uses the secondary RNG for the order of the two visual
-- waves. Damage reaches all eight neighbors on the landing tick.
local function spread(me: Object, s: State)
    local list = panels.region(me.panel_x, me.panel_y, regions.ring, panels.side_direction(me.alliance), 0, 0)
    local n = #list
    s.count = n
    if n > 0 then
        local here = battle.local_side()
        order.apply(list, 0, battle.console_shuffle_order(here, n, n))
        for _ = 1, 2 * n do battle.console_rng_positive(1 - here) end
        for i, p in list do s.burning[i] = p end
    end
    battle.hitbox(me, {
        panel_x = me.panel_x, panel_y = me.panel_y, element = 1, z = 0, region = regions.ring,
        self_type = collision.attack, target = collision.hits_navis,
        damage = me.damage, stamina = me.stamina, hit_mod = 3,
    })
    battle.play_sound(burst)
end

local function burn(s: State, first: number, last: number)
    for i = first, last do
        local p = s.burning[i]
        local x, y = field.center(panels.x(p), panels.y(p))
        battle.effect(Vec3.new(x, y, 0), fire)
    end
end

-- 080A9820 / 080A8CE8 / 080A8860. The three variants have different
-- AI warnings, impact areas, and lifetimes after landing.
local function projectile(id: string, ticks: number, gravity: number, cold: boolean, large: boolean): Kind
    local function land(me: Object, s: State)
        me:set_coordinates_from_panel()
        local p = me.pos
        me.pos = Vec3.new(p.x, p.y, 0)
        if not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
            battle.effect(me.pos, puff)
            me:set_lifecycle("destroy")
            return
        end
        if cold then
            battle.play_sound(crash)
            raise(me, pillar_ice, me.panel_y)
            raise(me, pillar_ice, me.panel_y - 1)
            raise(me, pillar_ice, me.panel_y + 1)
        else
            me.collision:set_region(regions.single)
            if large then
                spread(me, s)
                me.timer = 4
            else
                battle.effect(Vec3.new(p.x, p.y, 0xC_0000), blast)
                battle.play_sound(explode)
                me.timer = 18
            end
        end
        me:set_action(4)
    end

    local function after(me: Object, s: State)
        if cold then
            me:set_lifecycle("destroy")
            return
        end
        if large and me.timer == 4 then
            me.collision:set_region(nil)
            battle.effect(me.pos, fire)
            burn(s, 1, s.count // 2)
        end
        if me.timer > 0 then
            me.timer -= 1
            return
        end
        if large then
            burn(s, s.count // 2 + 1, s.count)
        else
            raise(me, pillar_fire, me.panel_y)
            me.collision:set_region(nil)
            me.visible = false
        end
        me:set_lifecycle("destroy")
    end

    return new.kind {
        id = id,
        pool = "attack",
        state = { x = "i8", y = "i8", count = "u8", burning = "u8[8]" },
        update = function(me: Object)
            local s = me.state :: State
            if me.lifecycle == "init" then
                me.sprite:load(if cold then ice else napalm)
                me.sprite.shadow = "ground"
                me.sprite:set_flip(me.alliance)
                me.anim, me.anim_loaded = if cold or large then 1 else 0, 0xFF
                me.visible = true
                me:set_panel_from_coordinates()
                if not cold then
                    if not me:create_collision() then
                        me:free()
                        return
                    end
                    me:setup_collision(collision.thrown, collision.hits_navis, 3)
                    me.collision:set_region(nil)
                end
                local x, y = field.center(s.x, s.y)
                me.vel = trajectory.in_ticks(me.pos, x, y, 0, ticks, gravity, me.alliance)
                me.timer = ticks
                warning.panel(me, s.x, s.y, if cold or large then ticks else 66)
                me:set_lifecycle("update")
            elseif me.lifecycle ~= "update" then
                me:destroy()
                return
            end

            if not cold then me.collision:remove() end
            if battle.over() then
                battle.effect(me.pos, puff)
                me:set_lifecycle("destroy")
            elseif not cold and not large and me.collision.hit_flags ~= 0 then
                battle.effect(me.pos, hit)
                me:set_lifecycle("destroy")
            elseif me.action == 4 then
                after(me, s)
            elseif me.timer == 0 then
                land(me, s)
            else
                if large and me.timer == 2 then warning.panel(me, s.x, s.y, 4, 0xF) end
                me.timer -= 1
                local p, v = me.pos, me.vel
                me.pos = Vec3.new(p.x + v.x, p.y + v.y, p.z + v.z)
                me.vel = Vec3.new(v.x, v.y, v.z + gravity)
                me:set_panel_from_coordinates()
                if not cold then me:update_collision_panels() end
                if bit32.btest(me.timer, 4) then
                    if cold then
                        panels.highlight_region(s.x, s.y, regions.wide, me.facing)
                    else
                        field.highlight(s.x, s.y)
                    end
                end
            end
            if not cold then
                if me.lifecycle == "destroy" then me.collision:set_region(nil) end
                me.collision:present()
            end
            me:update_sprite()
        end,
    }
end

local freezing = projectile("operator/ice-bomb", 50, -0x3000, true, false)
local heavy = projectile("operator/napalm-bomb", 45, -0xA000, false, true)
local light = projectile("operator/fire-bomb", 60, -0x3000, false, false)

local function launch(me: Object, kind: Kind, x: number, y: number)
    if x < 0 or x > 7 then return end
    local cold = kind == freezing
    local dx = if cold then 4 elseif kind == heavy then 8 else 16
    local z = if kind == heavy then 56 else 48
    local p = me.pos
    if not cold then battle.play_sound(cannon) end
    local o = battle.spawn(kind, Vec3.new(p.x + panels.side_direction(me.alliance) * dx * 65536, p.y, p.z + z * 65536))
    if o then
        local s = o.state :: State
        s.x, s.y = x, y
        o.alliance, o.element = me.alliance, if cold then 2 else 1
        o:set_damage_word(me.attack_damage)
    end
end

-- 080BFABC. Exclude the first shot's 3x3, unless it covers all
-- available enemy panels. The second shot consumes one draw.
local function second(me: Object, x: number, y: number)
    local left = me.alliance == 0
    local all = panels.filtered(if left then 0x20 else 0, if left then 0 else 0x20)
    if #all == 0 then return end
    local outside = {}
    for _, p in all do
        if math.abs(panels.x(p) - x) > 1 or math.abs(panels.y(p) - y) > 1 then
            table.insert(outside, p)
        end
    end
    local list = if #outside == 0 then all else outside
    local p = list[1 + battle.rng_positive() % #list]
    launch(me, light, panels.x(p), panels.y(p))
end

return { ice = freezing, napalm = heavy, bomb = light, launch = launch, second = second }
