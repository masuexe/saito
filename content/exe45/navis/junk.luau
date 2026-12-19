--!strict
-- BR4J 0808DD9A. Each operator keeps three successful row selections.
-- A piece owns its row until it leaves play, even after taking damage.
local regions = require("@exelib/regions")
local collision = require("../rules/collision")
local sparks = require("../lib/sparks")
local sprite = asset.sprite("junk-trash")
local appear = asset.sound("tops")
local launch = asset.sound("wood-strike")
local damage = asset.sound("damage")
local boom = asset.sound("hit-bomb-1")
local blast = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 }
local speeds = { 0x2_0000, 0x3_0000, 0x3_C000 }

-- 080A69D4 / 080A6A0C. Twenty-one stationary updates, then slide.
local function move(me: Object)
    if me.timer < 21 then
        if me.timer == 7 and me.anim == 0 then me.anim = 1 end
        me.timer += 1
        return
    end
    if me.timer == 21 then
        battle.play_sound(launch)
        if me.anim ~= 2 then
            local speed = speeds[1 + bit32.band(battle.rng_positive(), 255) % 3]
            me.vel = Vec3.new(me.facing * speed, 0, 0)
        end
        me.timer += 1
    end
    local p = me.pos
    me.pos = Vec3.new(p.x + me.vel.x, p.y, p.z)
    me:set_panel_from_coordinates()
    me:update_collision_panels()
end

-- Attack 96 (080A6870). Breaking the outer shell leaves a slower,
-- guarded piece. A second lethal hit destroys it.
local trash = new.kind {
    id = "operator/junk-trash",
    pool = "attack",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me:set_coordinates_from_panel()
            me.sprite:load(sprite)
            me.sprite.shadow = "ground"
            me.sprite:set_flip(bit32.band(battle.rng_positive(), 1))
            me.anim, me.anim_loaded, me.visible = 0, 0xFF, true
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side_or_blockers, 3)
            me.hp, me.max_hp = 1, 1
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:present()
            me:set_lifecycle("update")
            battle.play_sound(appear)
        end
        local c = me.collision
        c:remove()
        me:hit_spark()
        if battle.over() then
            me:destroy()
            return
        end
        if me:take_damage(0) < 0 then
            if me.anim == 2 then
                battle.effect(me.pos, blast)
                battle.play_sound(boom)
                battle.play_sound(damage)
                me:destroy()
                return
            end
            me.anim = 2
            battle.play_sound(damage)
            me.hp, me.max_hp = 10, 10
            me:set_status("guard", true)
            me.vel = Vec3.new(me.facing * 0xC000, 0, 0)
        elseif bit32.btest(c.hit_flags, if me.alliance == 0 then 0x0580_0000 else 0x0A80_0000) then
            me:destroy()
            return
        end
        if me.timer2 ~= me.panel_x then
            me.timer2 = me.panel_x
            c:set_region(regions.single)
        end
        if bit32.btest(c.hit_flags, if me.alliance == 0 then 0x5500_0000 else 0xAA00_0000) then
            c:set_region(nil)
        end
        if not battle.dimmed() then
            move(me)
            if not field.valid(me.panel_x, me.panel_y) then
                me:destroy()
                return
            end
            me:update_sprite()
        end
        c:present()
    end,
}

local function choose(side: number, oldest: number): number?
    local busy = {}
    for _, o in battle.objects_of(trash) do
        if o.alliance == side then busy[o.panel_y] = true end
    end
    if oldest ~= 0 then
        local r = bit32.band(battle.rng_positive(), 15)
        if r ~= 1 and r ~= 6 and r ~= 8 and r ~= 13 and not busy[oldest] then return oldest end
    end
    local free = {}
    for row = 1, 3 do
        if not busy[row] then table.insert(free, row) end
    end
    if #free < 2 then return free[1] end
    return free[1 + bit32.band(battle.rng_positive(), 255) % #free]
end

type State = { junk_delay: number, junk_last: number, junk_prev: number, junk_oldest: number }
local function tick(side: number, s: State)
    if s.junk_delay > 0 then
        s.junk_delay -= 1
        return
    end
    s.junk_delay = 119
    local row = choose(side, s.junk_oldest)
    if not row then return end
    s.junk_oldest, s.junk_prev, s.junk_last = s.junk_prev, s.junk_last, row
    local o = battle.spawn(trash)
    if o then
        o.panel_x, o.panel_y = 2 + 3 * side, row
        o.alliance = side
        o.run_while_dimmed = true
        o:set_damage_word(0x0080_000A)
    end
end

local function init(_owner: Object)
    -- 0808DB78 also rolls a direction, unused by controller 3.
    battle.rng_positive()
end
return { tick = tick, init = init }
