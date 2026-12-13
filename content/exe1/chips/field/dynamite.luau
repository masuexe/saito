--!strict
-- The same rays are used for detection, the travelling fuse sparks
-- (Eff40, 4f/panel) and the expanding blast (Eff42, 9f/panel).
local collision = require("../../rules/collision")
local effects = require("../../lib/effects")
local slot = require("./slot")
local BODY, FUSE, BLAST = asset.sprite("dynamite"), asset.sprite("fuse"), asset.sprite("bomb-blast")
local RISE, POP, BOOM = asset.sound("fade"), asset.sound("deleted"), asset.sound("hit-bomb")
local CENTER = new.effect { id = "field/dynamite-center", sprite = BLAST, anim = 0, palette = 0, steps = 29 }
type Ray = { dx: number, dy: number, spent: boolean }

local function launch(kind: Kind, me: Object, dx: number, dy: number)
    local x, y = me.panel_x + dx, me.panel_y + dy
    if not field.valid(x, y) then
        return
    end
    local o = battle.spawn(kind, me.pos)
    if o then
        o.alliance, o.flip = me.alliance, me.flip
        o.panel_x, o.panel_y = x, y
        o.state.dx, o.state.dy = dx, dy
        o:set_damage_word(me.damage)
    end
end

local spark = new.kind {
    id = "field/fuse",
    pool = "effect",
    state = { dx = "i8", dy = "i8" },
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.visible = true
            me.sprite:load(FUSE)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_animation(0)
            me.timer = 4
            me:set_lifecycle("update")
        end
        me.timer -= 1
        if me.timer == 0 then
            if not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me:set_coordinates_from_panel()
            me.panel_x += me.state.dx
            me.panel_y += me.state.dy
            me.timer = 4
        end
    end,
}

local ray: Kind
ray = new.kind {
    id = "field/dynamite-blast",
    pool = "attack",
    state = { dx = "i8", dy = "i8", spent = "bool" },
    update = function(me: Object)
        local s = me.state :: Ray
        if me.lifecycle == "init" then
            if not me:create_collision() then
                me:free()
                return
            end
            me.visible = true
            me:set_coordinates_from_panel()
            me.sprite:load(BLAST)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_animation(0)
            me:setup_collision(collision.attack, collision.ally_and_obstacle, 2)
            me:set_lifecycle("update")
            me.timer = 0
            battle.play_sound(BOOM)
        elseif not s.spent then
            me.collision:remove()
            s.spent = me.collision.hit_flags ~= 0
        end
        if battle.over() or me.timer == 29 then
            me:destroy()
            return
        end
        if not s.spent then
            me.collision:present()
        end
        if me.timer == 9 then
            launch(ray, me, s.dx, s.dy)
        end
        me.timer += 1
        me.sprite:step()
    end,
}

local function scans(me: Object, dx: number, dy: number): boolean
    local target = battle.player(1 - me.alliance)
    if not target or not target.active then
        return false
    end
    local x, y = me.panel_x + dx, me.panel_y + dy
    while field.valid(x, y) do
        if x == target.panel_x and y == target.panel_y then
            return true
        end
        x, y = x + dx, y + dy
    end
    return false
end

local dynamite = new.kind {
    id = "field/dynamite",
    pool = "attack",
    state = { tier = "u8" },
    update = function(me: Object)
        if battle.over() then
            slot.release(me)
            return
        end
        local tier = me.state.tier
        if me.lifecycle == "init" then
            me.sprite:load(BODY)
            me.sprite.shadow = "ground"
            me.sprite:set_flip(1 - me.alliance)
            me.sprite:set_animation(3)
            me.sprite.palette = tier - 1
            me.visible = true
            me:set_lifecycle("update")
            battle.play_sound(RISE)
        end
        me.sprite:step()
        if not me.has_collision then
            if me.sprite.steps >= 13 and slot.arm(me, 30) then
                me.sprite:set_animation(tier - 1)
                me.timer = 0
            end
            return
        end
        local dx, dy = if tier == 3 then 0 else me.facing, if tier == 1 then 0 else 1
        if me.action == 4 then
            me.timer -= 1
            if me.timer == 0 then
                launch(ray, me, dx, dy)
                -- The straight paths coincide, so this is a single damage panel.
                if dy ~= 0 then
                    launch(ray, me, dx, -dy)
                end
                battle.effect(me.pos, CENTER, me.alliance)
                battle.play_sound(BOOM)
                slot.release(me)
            end
            return
        end
        me.timer += 1
        if slot.broken(me) or me.timer >= 3000 then
            battle.effect(me.pos, effects.deletion, me.alliance)
            battle.play_sound(POP)
            slot.release(me)
            return
        end
        if me.timer % 24 == 0 then
            launch(spark, me, dx, dy)
            launch(spark, me, dx, -dy)
        end
        if scans(me, dx, dy) or (dy ~= 0 and scans(me, dx, -dy)) then
            me:set_action(4)
            me.timer = 8
        else
            me.collision:present()
        end
    end,
}

return function(tier: number): DimHook
    return slot.in_front("dynamyt", dynamite, tier, 48, 60)
end
