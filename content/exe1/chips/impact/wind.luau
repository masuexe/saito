--!strict
-- Atk43 checks its panel for the whole interval. Each interval can
-- connect once, including when a target steps into an existing vortex.
local attachment = require("@exelib/attachment")
local obj_attachment = require("../../objects/attachment")
local collision = require("../../rules/collision")
local sparks = require("../../lib/sparks")
local strike = require("../../lib/strike")
local ARM = attachment.look { sprite = asset.sprite("wind-arm"), palette = 0 }
local VORTEX = asset.sprite("vortex")
local WIND = asset.sound("vortex")

type State = { interval: number, hit: boolean }
local vortex = new.kind {
    id = "impact/vortex",
    pool = "attack",
    state = { interval = "u8", hit = "bool" },
    update = function(me: Object)
        local s = me.state :: State
        if battle.over() then
            me:destroy()
            return
        end
        if me.lifecycle == "init" then
            if not me:create_collision() then
                me:free()
                return
            end
            me:set_coordinates_from_panel()
            me.sprite:load(VORTEX)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_animation(0)
            me.sprite:set_flip(1 - me.alliance)
            me.visible = true
            battle.play_sound(WIND)
            me.timer = 0
            me:set_lifecycle("update")
        else
            if not s.hit then
                local c = me.collision
                c:remove()
                if c.hit_flags ~= 0 then
                    me:hit_spark()
                    s.hit = true
                end
            end
            me.timer += 1
            if me.timer >= 60 then
                me:destroy()
                return
            end
            me.sprite:step()
        end
        if me.timer % s.interval == 0 then
            s.hit = false
            me:setup_collision(collision.attack, collision.ally_and_obstacle, 2)
            me.collision:set_hit_effect(sparks.plain)
        end
        if not s.hit then
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
        end
    end,
}

local function pose(me: Object, anim: number)
    local old = me.related1
    if old then
        old:free()
    end
    me:set_animation(23 + anim)
    attachment.attach(obj_attachment.kind, me, ARM, "related", { anim = anim })
end

return function(id: string, codes: { string }, rarity: number, interval: number): ChipSpec
    return {
        codes = codes, class = "standard", family = "null", element = "null", rarity = rarity,
        damage = 30, flags = { "has_damage" }, lockout = 30,
        action = new.action {
            id = id,
            state = { timer = "u8" },
            update = function(me: Object, s: { timer: number })
                if me.step_init == 0 then
                    me:set_status("using_action", true)
                    pose(me, 0)
                    me.step_init = 4
                    s.timer = 0
                    return
                end
                s.timer += 1
                if s.timer == 11 then
                    pose(me, 2)
                    local x = me.panel_x + 2 * me.facing
                    if field.valid(x, me.panel_y) then
                        local o = battle.spawn(vortex, me.pos)
                        if o then
                            o.panel_x, o.panel_y = x, me.panel_y
                            o.alliance, o.flip = me.alliance, me.flip
                            o:set_damage_word(strike.power(me))
                            ;(o.state :: State).interval = interval
                        end
                    end
                elseif s.timer == 71 then
                    pose(me, 3)
                elseif s.timer == 76 then
                    me.related1 = nil
                    me:exit_attack()
                end
            end,
        },
    }
end
