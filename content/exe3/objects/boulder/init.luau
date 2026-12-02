--!strict
-- EXE3 stage boulder (AtkObj 0x0B, A6BE 0x080D6E40, stage actor type 0x02 at 0x08005B38):
--   - Sprite `10-09` (`boulder`, `shadow = "with_sprite"`), 500 HP, 100 damage, 6000t lifetime.
--   - Neutral obstacle (`collision.neutral_object` vs `collision.everything`, `hit_mod = 3`), never pushed.
--   - On 0 HP: 2 rock debris + dust splash at z+16px + SFX 0x95 (`boulder-land`); on non-0 HP removal: puff at z+12px.

local collision = require("../rules/collision")
local common_debris = require("@exelib/rock/debris")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local BOULDER_SPRITE = asset.sprite("boulder") -- A6BE 10-09
local DEBRIS_SPRITE = asset.sprite("dust") -- A6BE 14-0a
local VANISH_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 0, palette = 0, steps = 16 } -- SimpleFx 0x14: 14-02 anim 0
local DUST_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 } -- debris dust
local BREAK_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 4 } -- SimpleFx 2: 14-09 anim 0
local BREAK_SOUND = asset.sound("boulder-land") -- A6BE 0x95

local DEBRIS = common_debris.make_kind("boulder/debris", DEBRIS_SPRITE, DUST_FX)

local HP = 500
local DAMAGE = 100
local LIFETIME = 6000

local function destroy_boulder(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    local p = me.pos
    if me.hp ~= 0 then
        battle.effect(Vec3.new(p.x, p.y, p.z + 0x0C_0000), VANISH_FX)
    else
        for _ = 1, 2 do
            common_debris.spawn(DEBRIS, battle.jitter(0xF, p), 0)
        end
        battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), BREAK_FX)
        battle.play_sound(BREAK_SOUND)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = function(me: Object)
        me.run_while_paused = false
        obstacle.return_to_idle(me)
    end,
    [2] = destroy_boulder,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.knocked_back,
    [8] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
        end
    end,
}

local function tick(me: Object)
    me.visible = true
    me.sprite.white = false
    obstacle.take_hits(me, "ignored")
    me:hit_spark()
    obstacle.tick_lifetime(me)
    local a = obstacle.react(me, "spares_bodies")
    if a then
        local fn = ACTIONS[a]
        if fn then
            fn(me)
        end
    end
    me:update_sprite()
    if me.has_collision then
        me.collision:present()
    end
end

local boulder = {}

boulder.kind = new.kind {
    id = "boulder",
    pool = "attack",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(BOULDER_SPRITE)
            sprite.shadow = "with_sprite"
            me.anim, me.anim_loaded = 0, 0
            sprite:set_animation(0)
            sprite:step()
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = HP, HP
            me:set_damage_word(DAMAGE)
            me.timer = LIFETIME
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(regions.single)
            me.collision:present()
            me.lifecycle = "update"
            tick(me)
        elseif l == "update" then
            tick(me)
        else
            me:destroy()
        end
    end,
    place = function(spec: PlaceSpec): Object?
        local x, y = spec.panel_x, spec.panel_y
        if not field.valid(x, y) then
            return nil
        end
        local panel = field.panel(x, y)
        local side = if panel then panel.alliance else spec.side
        local o = battle.spawn(boulder.kind)
        if not o then
            return nil
        end
        o.panel_x, o.panel_y = x, y
        o.alliance = side
        o:set_damage_word(DAMAGE)
        o.run_while_paused = true
        obstacle.register(o, side, 0)
        return o
    end,
}

return boulder
