--!strict
-- Atk0E (AREE 0x08070800). Each panel advances independently of its
-- collision. GutsMan uses sub 0, a single hit on entry during the dim.
local regions = require("@exelib/regions")
local collision = require("../rules/collision")
local hitbox = require("./hitbox")
local sparks = require("./sparks")

local SPRITE = asset.sprite("guts-wave")
local SOUND = asset.sound("shockwave")

type State = { delay: number, guts: boolean, hit: boolean }

local kind: Kind
local function spawn(side: number, x: number, y: number, damage: number, delay: number, guts: boolean)
    -- Sub 0 bypasses both floor checks (AREE 0x08070844 and 0x08070974).
    if not field.valid(x, y) or (not guts and not field.solid(x, y)) then
        return
    end
    local wave = battle.spawn(kind, Vec3.zero)
    if wave then
        wave.alliance = side
        wave.panel_x, wave.panel_y = x, y
        wave.run_while_dimmed = guts
        wave:set_damage_word(damage)
        local s = wave.state :: State
        s.delay, s.guts = delay, guts
    end
end

kind = new.kind {
    id = "shockwave",
    pool = "attack",
    state = { delay = "u8", guts = "bool", hit = "bool" },
    update = function(me: Object)
        local s = me.state :: State
        if me.lifecycle == "destroy" or battle.over() then
            me:destroy()
            return
        end
        if me.lifecycle == "init" then
            me:set_coordinates_from_panel()
            me.sprite:load(SPRITE)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.sprite:set_animation(0)
            me.visible = true
            battle.play_sound(SOUND)
            if s.guts then
                -- AREE `Atk0E` (`0x08070800`): GutsMan waves check enemy actor presence before
                -- spawning `ColAttr[1]` damage, so obstacles are never damaged.
                if bit32.btest(field.flags(me.panel_x, me.panel_y), if me.alliance == 0 then 0x0400_0000 else 0x0800_0000) then
                    hitbox.spawn(me, {
                        panel_x = me.panel_x, panel_y = me.panel_y, z = 0,
                        region = regions.single, element = 0, hit_effect = sparks.plain,
                        target = collision.enemy_only, self_type = collision.attack,
                        damage = me.damage, hit_mod = 2,
                    })
                end
            elseif me:create_collision() then
                me:setup_collision(collision.attack, collision.ally_and_obstacle, 2)
                me.collision:set_hit_effect(sparks.plain)
                me.collision:present()
                field.highlight(me.panel_x, me.panel_y)
            else
                me:free()
                return
            end
            me.timer = 0
            me:set_lifecycle("update")
            return
        end
        me.timer += 1
        local lost_floor = not s.guts and me.timer < s.delay and not field.solid(me.panel_x, me.panel_y)
        local expired = me.timer >= 24
        if not s.guts and not s.hit then
            local c = me.collision
            c:remove()
            if c.hit_flags ~= 0 then
                me:hit_spark()
                s.hit = true
            elseif not lost_floor and not expired then
                -- A retired wave's slot can be reused by a cube on another panel.
                c:present()
                field.highlight(me.panel_x, me.panel_y)
            end
        end
        if lost_floor then
            me:destroy()
            return
        end
        if me.timer == s.delay then
            spawn(me.alliance, me.panel_x + me.facing, me.panel_y, me.damage, s.delay, s.guts)
        end
        -- All variants retire on cue 1 before the end of the animation.
        if expired then
            me:destroy()
        else
            me.sprite:step()
        end
    end,
}

return { spawn = spawn }
