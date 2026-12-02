--!strict
-- EXE3 Anubis / PoisPhar destructible 300-HP statue obstacle (ROM AtkObj 0x4C, A6BE 0x080DF75C).
-- Drops from sky (z=160 at 8 px/f), lands with SFX 0x7E + 30t shake on solid unoccupied panel,
-- drains 1 HP/period across opponent area (`collision.drain`) + rising bubbles every 16t.

local collision = require("../../rules/collision")
local regions = require("@exelib/regions")
local rising_bubble = require("../../objects/rising_bubble")

local statue = {}

local ANUBIS_SPRITE = asset.sprite("guardian") -- 0c-29: anim 1 pal 1 = Anubis, pal 0 = PoisPhar
local SMALL_PUFF_SPRITE = asset.sprite("small-puff")

local PUFF_FX = new.effect { sprite = SMALL_PUFF_SPRITE, anim = 1, palette = 0, steps = 12 }
local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 }

local LAND_SOUND = asset.sound("crack-shot")
local BLAST_SOUND = asset.sound("hit-bomb")

local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x0F880080
local FALL_HEIGHT, FALL_SPEED = 0xA0_0000, 0x8_0000
local DRAIN_ELEMENT, DRAIN_DAMAGE, DRAIN_COUNTER = 5, 1, 0x81

type AnubisState = {
    hp: number,
    period: number,
    anim: number,
    palette: number,
    bubble_in: number,
}

local function anubis_bubble_panel(me: Object): (number?, number?)
    local opp_side = bit32.bxor(me.alliance, 1)
    local candidates: { number } = {}
    for y = 3, 1, -1 do
        for x = 6, 1, -1 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and not (x == me.panel_x and y == me.panel_y) then
                table.insert(candidates, bit32.bor(x, bit32.lshift(y, 4)))
            end
        end
    end
    if #candidates == 0 then
        return nil, nil
    end
    local b = candidates[battle.rng_positive() % #candidates + 1]
    return bit32.band(b, 7), bit32.rshift(b, 4)
end

local function anubis_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    -- ROM 0x080DF968: lifecycle destroy unconditionally plays `0x76` (`hit-bomb`) + `14-00` anim 0 (27t) at `z + 16px`.
    local p = me.pos
    battle.play_sound(BLAST_SOUND)
    battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), BLAST_FX)
    me.visible = false
    me:set_lifecycle("destroy")
end

local ANUBIS_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        local p = me.pos
        local z = int.i32(p.z - FALL_SPEED)
        me.pos = Vec3.new(p.x, p.y, z)
        if z > 0 then
            return
        end
        me.pos = Vec3.new(p.x, p.y, 0)
        if field.solid(me.panel_x, me.panel_y) then
            battle.shake_camera(2, 30)
            if field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
                me.collision:set_region(regions.single)
                battle.play_sound(LAND_SOUND)
                me:set_action(obstacle.action_byte(me, 8))
                return
            end
        end
        me.collision:set_region(nil)
        me.hp = 0
        me:set_action(2)
    end,
    [1] = obstacle.return_to_idle,
    [2] = anubis_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.knocked_back,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() or battle.time_up() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        if battle.dimmed() then
            return
        end
        local s = me.state :: AnubisState
        if s.bubble_in <= 1 then
            s.bubble_in = 16
            local bx, by = anubis_bubble_panel(me)
            if bx and by then
                local cx, cy = field.center(bx, by)
                rising_bubble.spawn(Vec3.new(cx, cy, 0), 1)
            end
        else
            s.bubble_in -= 1
        end
        local t = me.timer2 - 1
        me.timer2 = t
        if t > 0 then
            return
        end
        me.timer2 = s.period
        battle.hitbox(me, {
            panel_x = me.panel_x,
            panel_y = me.panel_y,
            element = DRAIN_ELEMENT,
            z = me.pos.z,
            region = regions.other_area[me.alliance],
            hit_effect = nil,
            target = collision.nothing,
            self_type = collision.drain,
            damage = DRAIN_DAMAGE,
            stamina = DRAIN_COUNTER,
            hit_mod = 0,
        })
    end,
}

statue.kind = new.kind {
    id = "poison/anubis-statue",
    pool = "attack",
    state = { hp = "u16", period = "u8", anim = "u8", palette = "u8", bubble_in = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: AnubisState
            me.visible = true
            local sprite = me.sprite
            sprite:load(ANUBIS_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = s.palette
            -- ROM 0x080DF7AE: `0c-29` raw art faces LEFT; `alliance ^ 1` flips Side 0 right and Side 1 left.
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = s.anim, s.anim
            sprite:set_animation(s.anim)
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, FALL_HEIGHT)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = s.hp, s.hp
            me.timer = 6000
            me.timer2 = 1
            s.bubble_in = 1
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me, "keeps_damage")
            me:hit_spark()
            obstacle.tick_lifetime(me)
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = ANUBIS_ACTIONS[a]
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

function statue.spawn(owner: Object, x: number, y: number, hp: number, period: number, anim: number, palette: number?): Object?
    local o = battle.spawn(statue.kind)
    if not o then
        return nil
    end
    o.panel_x, o.panel_y = x, y
    o.alliance, o.flip = owner.alliance, owner.flip
    o.run_while_dimmed = true
    local s = o.state :: AnubisState
    s.hp = hp
    s.period = period
    s.anim = anim
    s.palette = palette or 0
    obstacle.register(o, owner.alliance, 1)
    return o
end

return statue
