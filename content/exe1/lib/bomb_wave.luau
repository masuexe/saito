--!strict
-- Eff11 (AREE 0807DCE4 / AREJ 0807DA40). TimeBom uses a live collision,
-- NumbrMan strikes the actor on each panel during dimming. Both advance
-- on sprite 206 anim 0's final tick. The initial timer value 8 is unused.
local strike = require("./strike")
local collision = require("../rules/collision")
local BLAST = asset.sprite("deletion")
local BOOM = asset.sound("hit-bomb")
local wave = new.kind {
    id = "bomb-wave",
    pool = "attack",
    state = { spent = "bool" },
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(BLAST)
            me.sprite.shadow = "with_sprite"
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
        elseif me.has_collision and not me.state.spent then
            me.collision:remove()
            me.state.spent = me.collision.hit_flags ~= 0
        end
        if me.timer == 16 then
            me.panel_x += me.facing
            me.timer = 0
        end
        if battle.over() or not field.valid(me.panel_x, me.panel_y) then
            me:destroy()
            return
        end
        if me.timer == 0 then
            me:set_coordinates_from_panel()
            me.sprite:set_animation(0)
            battle.play_sound(BOOM)
            if me.run_while_dimmed then
                local target = battle.player(1 - me.alliance)
                if target and target.active and target.panel_x == me.panel_x and target.panel_y == me.panel_y then
                    strike.panel(me, me.panel_x, me.panel_y, me.damage, 0, 2)
                end
            else
                if not me.has_collision then
                    if not me:create_collision() then
                        me:free()
                        return
                    end
                    me:setup_collision(collision.attack, collision.ally_and_obstacle, 2)
                end
                me.collision.panel_x = me.panel_x
                me.state.spent = false
            end
        end
        if me.has_collision and not me.state.spent then
            me.collision:present()
        end
        me.sprite:step()
        me.timer += 1
    end,
}

return function(owner: Object, x: number, damage: number)
    for y = 1, 3 do
        local row = battle.spawn(wave, owner.pos)
        if row then
            row.alliance, row.flip = owner.alliance, owner.flip
            row.run_while_dimmed = owner.run_while_dimmed
            row.panel_x, row.panel_y = x, y
            row:set_damage_word(damage)
        end
    end
end
