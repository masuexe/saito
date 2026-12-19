--!strict
local collision = require("../rules/collision")
local regions = require("@exelib/regions")
local sine = require("../rules/math").sine
local sparks = require("../lib/sparks")
local dust = require("../lib/rock").effects.dust
local sprite = asset.sprite("knightman-ball")
local shoot = asset.sound("cannon")
local swing = asset.sound("knight-spin")

-- BR4J 080A972C. One revolution in 32 ticks, starting behind the user.
local function place(me: Object, owner: Object)
    local angle = me.timer
    local x = owner.pos.x - me.facing * sine[angle + 65] * 30 * 256
    local y = owner.pos.y + sine[angle + 1] * 30 * 256
    me.pos = Vec3.new(x, y, 0x10_0000)
end

-- 080A9500 / 080A961C. Both balls consume a hit until their next panel.
local function ball(id: string, spin: boolean)
    return new.kind {
        id = id,
        pool = "attack",
        update = function(me: Object)
            local owner = if spin then battle.player(me.alliance) else nil
            if me.lifecycle == "init" then
                me.sprite:load(sprite)
                me.sprite.shadow = "with_sprite"
                me.sprite:set_flip(me.alliance)
                me.anim, me.anim_loaded = 19, 0xFF
                me.visible = true
                me.timer = 0
                if owner then
                    place(me, owner)
                elseif not spin then
                    battle.effect(me.pos, dust)
                end
                me:set_panel_from_coordinates()
                if not me:create_collision() then
                    me:free()
                    return
                end
                me:setup_collision(collision.breaking, collision.hits_navis, 3)
                me.collision:set_hit_effect(sparks.breaking)
                if spin then battle.play_sound(swing) end
                me:set_lifecycle("update")
            elseif me.lifecycle ~= "update" then
                me:destroy()
                return
            end
            local c = me.collision
            c:remove()
            if c.hit_flags ~= 0 then c:set_region(nil) end
            local x, y = me.panel_x, me.panel_y
            local p = me.pos
            local finished = if spin then not owner or me.timer + 8 >= 256 else math.abs(p.x // 65536) > 150
            if finished then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if owner then
                me.timer += 8
                place(me, owner)
            else
                me.pos = Vec3.new(p.x + me.facing * 0x4_0000, p.y, p.z)
            end
            me:set_panel_from_coordinates()
            me:update_collision_panels()
            if x ~= me.panel_x or y ~= me.panel_y then c:set_region(regions.single) end
            if field.valid(me.panel_x, me.panel_y) then field.highlight(me.panel_x, me.panel_y) end
            c:present()
            me:update_sprite()
        end,
    }
end

local crusher = ball("operator/knight-ball", false)
local orbit = ball("operator/knight-spin", true)

local function launch(me: Object, spin: boolean)
    me:set_animation(if spin then 15 else 10)
    local worn = me.related2
    if worn then
        worn.phase_init = 1
        worn.visible = false
    end
    local p = me.pos
    local o = battle.spawn(if spin then orbit else crusher, Vec3.new(p.x + me.facing * 0x28_0000, p.y, 0x2A_0000))
    if o then
        o.alliance = me.alliance
        o:set_damage_word(me.attack_damage)
    end
    if not spin then battle.play_sound(shoot) end
end

local function restore(me: Object)
    local worn = me.related2
    if worn then worn.phase_init = 0 end
end

return { launch = launch, restore = restore }
