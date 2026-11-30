--!strict
-- EXE3 diving shuriken attack object (used by AntiDmg B+Left, AntiDmg chip trap, and BodyGrd PA).

local collision = require("../rules/collision")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local shuriken = {}

local SPRITE = asset.sprite("shuriken")
local LAND_SOUND = asset.sound("panel-crack") -- ROM 0x7B (0x080D7E12)
local THROW_SOUND = asset.sound("obstacle-lift") -- ROM 0xB7 (0x080B21C0)

-- A6BE AtkObj 0x13 (0x080D7CFC..0x080D7E8A):
--   - `0c-1d` anim 0 (12t) bakes the entire diagonal dive + ground shadow into OAM offsets around `(cx, cy, 0)`.
--   - Action 0/4 (15t total): hidden for 8 ticks while highlighting `(panel_x, panel_y)`, then visible at `timer == 7`
--     playing `0c-1d` anim 0; at `timer == 0`, enables `regions.single` collision, plays `0x7B`, enters Action 8 (30t).
--   - Action 8 (30t): disarms collision after 2 ticks (`timer == 28`), holds stuck shuriken until `timer == 0`.
--   - Action 12 (20t): blinks visibility (`bit32.btest(timer, 2) == false`) for 20 ticks, then frees.
local FLIGHT_TICKS = 15
local REVEAL_AT = 7
local STUCK_TICKS = 30
local DISARM_AT = 28
local BLINK_TICKS = 20

type State = {
    hit_mod: number,
}

local function init(me: Object)
    if battle.over() or not field.valid(me.panel_x, me.panel_y) then
        me:free()
        return
    end
    local sprite = me.sprite
    sprite:load(SPRITE)
    sprite.shadow = "with_sprite"
    me.anim, me.anim_loaded = 0, 0
    sprite:set_animation(0)
    sprite:step()
    -- A6BE 0x080D7D46: `neg r0, alliance; add r0, #1` -> raw `0c-1d` dives from right-to-left (Side 1), so flip on Side 0!
    sprite:set_flip(bit32.bxor(me.alliance, 1))
    me:set_coordinates_from_panel()
    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
    me.visible = false
    if not me:create_collision() then
        me:free()
        return
    end
    local s = me.state :: State
    me:setup_collision(collision.thrown_slash, collision.hits_navis, s.hit_mod)
    me.collision:set_hit_effect(sparks.plain)
    me.collision:set_region(nil)
    me.collision:present()
    battle.play_sound(THROW_SOUND)
    me.timer = FLIGHT_TICKS
    me.action = 0
    me:set_lifecycle("update")
end

local function tick(me: Object)
    local c = me.collision
    c:remove()
    if c.hit_flags ~= 0 then
        me:hit_spark()
        c:set_region(nil)
    end
    if battle.over() then
        c:set_region(nil)
        me.visible = false
        me:set_lifecycle("destroy")
        return
    end
    if me.action == 0 then
        field.highlight(me.panel_x, me.panel_y)
        if me.timer == REVEAL_AT then
            me.anim, me.anim_loaded = 0, 0xFF
            me.visible = true
        end
        local t = me.timer - 1
        me.timer = t
        if t == 0 then
            c:set_region(regions.single)
            battle.play_sound(LAND_SOUND)
            me.action = 8
            me.timer = STUCK_TICKS
        end
    elseif me.action == 8 then
        if me.timer == DISARM_AT then
            c:set_region(nil)
        end
        local t = me.timer - 1
        me.timer = t
        if t == 0 then
            me.action = 12
            me.timer = BLINK_TICKS
        end
    else
        local t = me.timer - 1
        me.timer = t
        if t <= 0 then
            c:set_region(nil)
            me.visible = false
            me:set_lifecycle("destroy")
            return
        end
        me.visible = not bit32.btest(t, 2)
    end
    if me.visible then
        me:update_sprite()
    end
    c:present()
end

shuriken.kind = new.kind {
    id = "shuriken",
    pool = "attack",
    state = { hit_mod = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            init(me)
        elseif l == "update" then
            tick(me)
        else
            me:destroy()
        end
    end,
}

function shuriken.spawn(owner: Object, x: number, y: number, element: number, hit_mod: number, damage: number): Object?
    local o = battle.spawn(shuriken.kind)
    if not o then
        return nil
    end
    o.panel_x, o.panel_y = x, y
    o.element = element
    o.alliance, o.flip = owner.alliance, owner.flip
    o:set_damage_word(damage)
    ;(o.state :: State).hit_mod = hit_mod
    return o
end

-- Helper: pick an alive opponent actor panel (defaults to opponent's center panel if none found).
function shuriken.target_enemy(owner: Object): (number?, number?)
    local opp = bit32.bxor(owner.alliance, 1)
    local actors = battle.alive_actors(opp)
    if #actors == 0 then
        return nil, nil
    end
    local pick = actors[battle.rng_positive() % #actors + 1]
    return pick.panel_x, pick.panel_y
end

return shuriken
