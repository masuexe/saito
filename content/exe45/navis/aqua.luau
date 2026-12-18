--!strict
-- AquaMan's own Aqua Shot, BR4J 0809892C. The gun placed by his chip
-- (attack 33) has a separate life cycle.
local collision = require("../rules/collision")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local puff = require("../lib/rock").effects.puff
local spray = asset.sprite("aqua-shot")
local fire = asset.sound("aqua-shot")
local pop = asset.sound("bubble-burst")
local burst = new.effect { sprite = asset.sprite("bubble-burst"), anim = 0, palette = 0, steps = 26 }

-- 08098A24. The damage extends one panel past the landing point.
-- With flag 1E30 clear, the crack only affects the landing panel.
local function land(me: Object)
    local x, y = me.panel_x, me.panel_y
    if not field.solid(x, y) then
        battle.effect(me.pos, puff)
        me:set_lifecycle("destroy")
        return
    end
    me.collision:set_region(regions.long)
    battle.region_effects(x, y, regions.long, bit32.bxor(me.alliance, me.flip), burst, 0)
    field.crack(x, y)
    battle.play_sound(pop)
    me.visible = false
    me.action = 4
end

-- 08098A18 -> 080B41DA. Effect 83 marks the AI warning grid, not
-- the visible panel highlight. Its countdown outlives the projectile.
local warning = new.kind {
    id = "operator/aqua-warning",
    pool = "effect",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me:set_panel_from_coordinates()
            me.timer = 20
            me:set_lifecycle("update")
        elseif me.timer == 0 or me.lifecycle ~= "update" then
            me:free()
        else
            me.timer -= 1
        end
    end,
}

-- 080255E8 filters out friendly warnings when evaluating danger.
-- Step candidates (080257EE, 08010610) reject any nonzero warning.
local function warned(x: number, y: number, ignore_side: number?): boolean
    for _, w in battle.objects_of(warning) do
        if w.alliance ~= ignore_side and w.panel_y == y and (w.panel_x == x or w.panel_x + w.facing == x) then
            return true
        end
    end
    return false
end

local shot = new.kind {
    id = "operator/aqua-shot",
    pool = "attack",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(spray)
            me.sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.sprite.shadow = "with_sprite"
            me.visible = true
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_panel_from_coordinates()
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.aqua)
            me.collision:set_region(nil)
            me.vel = Vec3.new(me.facing * 0x2_CCCC, 0, 0)
            me.timer = 20
            me:set_lifecycle("update")
            battle.play_sound(fire)
        elseif me.lifecycle ~= "update" then
            me:destroy()
            return
        end

        local c = me.collision
        c:remove()
        me:hit_spark()
        if me.action == 4 or c.hit_flags ~= 0 then
            c:set_region(nil)
            me:set_lifecycle("destroy")
            return
        elseif me.timer == 0 then
            land(me)
        else
            if me.timer == 10 then
                local w = battle.spawn(warning, me.pos)
                if w then
                    w.alliance, w.flip = me.alliance, me.flip
                end
            end
            local p, v = me.pos, me.vel
            me.pos = Vec3.new(p.x + v.x, p.y, p.z + v.z)
            me.vel = Vec3.new(v.x, 0, v.z - 0xF5C)
            me.timer -= 1
            me:set_panel_from_coordinates()
            me:update_collision_panels()
        end
        c:present()
        me:update_sprite()
    end,
}

local flash = new.effect { sprite = spray, anim = 0, palette = 0, steps = 12 }
local function launch(me: Object)
    local p = me.pos
    local o = battle.spawn(shot, Vec3.new(p.x + me.facing * 0x18_0000, p.y, 0xC_0000))
    if o then
        o.alliance, o.flip, o.element = me.alliance, me.flip, 2
        o:set_damage_word(me.attack_damage)
    end
    battle.effect(p, flash, bit32.bxor(me.alliance, me.flip))
end

return { launch = launch, warned = warned }
