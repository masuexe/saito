--!strict
local collision = require("../rules/collision")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")
local sprite = asset.sprite("plant-vine")
local sound = asset.sound("plant-vine")

-- BR4J 080AA330. A missed vine stays armed through its opening animation.
-- A hit consumes the region, leaving the second animation on the panel.
local vine = new.kind {
    id = "operator/plant-vine",
    pool = "attack",
    update = function(me: Object)
        if me.lifecycle == "init" then
            if not field.solid(me.panel_x, me.panel_y) or not me:create_collision() then
                me:free()
                return
            end
            me:set_coordinates_from_panel()
            me.sprite:load(sprite)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(me.alliance)
            me.visible = true
            me.anim, me.anim_loaded = 0, 0xFF
            me:setup_collision(collision.thrown, collision.hits_navis, 0)
            me.collision.status_base = statuses.paralyze_90
            me.collision:set_hit_effect(sparks.wood)
            me.collision:present()
            me.timer = 0
            me:set_lifecycle("update")
        elseif me.lifecycle == "update" and battle.over() then
            me.collision:remove()
            me.collision:set_region(nil)
            me:destroy()
            return
        elseif me.lifecycle ~= "update" then
            me:destroy()
            return
        else
            local c = me.collision
            c:remove()
            me:hit_spark()
            if me.action == 0 and c.hit_flags ~= 0 then
                c:set_region(nil)
                me.action = 4
                me.timer = 0
            end
            if not battle.dimmed() then
                me.timer += 1
                if me.action == 0 then
                    if me.timer >= 42 then me:set_lifecycle("destroy") end
                else
                    if me.sprite.steps >= 40 then me.anim = 1 end
                    if me.timer >= 61 and me.anim == 1 then me:set_lifecycle("destroy") end
                end
            end
            if me.lifecycle == "destroy" then c:set_region(nil) end
            c:present()
        end
        if not battle.dimmed() then me:update_sprite() end
    end,
}

-- 080C0A96 uses the reverse panel scan at 0800A820 while blind or confused.
local function aim(me: Object, enemy: Object?): (number?, number?)
    if not me:status("blind") and not me:status("confused") then
        if enemy and field.solid(enemy.panel_x, enemy.panel_y) then
            return enemy.panel_x, enemy.panel_y
        end
        return nil, nil
    end
    local left = me.alliance == 0
    local choices = {}
    for y = 3, 1, -1 do
        for x = 6, 1, -1 do
            if (x ~= me.panel_x or y ~= me.panel_y)
                and field.check(x, y, if left then 0x30 else 0x10, if left then 0x0F880080 else 0x0F8800A0) then
                table.insert(choices, { x, y })
            end
        end
    end
    if #choices == 0 then return nil, nil end
    local point = choices[1 + battle.rng_positive() % #choices]
    return point[1], point[2]
end

local function spawn(me: Object, x: number, y: number)
    local o = battle.spawn(vine)
    if o then
        o.panel_x, o.panel_y = x, y
        o.alliance, o.element = me.alliance, 4
        o.run_while_dimmed = true
        o:set_damage_word(me.attack_damage)
    end
    field.set_type(x, y, "grass")
    battle.play_sound(sound)
end

return { spawn = spawn, aim = aim }
