--!strict
-- Dim22 and Act38. The actor flies in the caller's row during dimming.
-- The hit test uses the leading panel once on each 40-pixel crossing.
local dim = require("../../lib/dim")
local strike = require("../../lib/strike")
local BODY = asset.sprite("megaman")
local SS_BODY = asset.sprite("ssrockman")
local SUCK = asset.sound("burst")
local WINGS = asset.sprite("mosquito")
local START = new.effect { id = "field/mosquito-start", sprite = WINGS, anim = 0, palette = 0, steps = 36 }
local FLY = new.effect { id = "field/mosquito-fly", sprite = WINGS, anim = 1, palette = 0, steps = 32 }

local function front(p: Vec3): Vec3
    return Vec3.new(p.x, p.y + 0x1_0000, p.z + 0x1_0000)
end

local function overlay(me: Object, fx: Effect)
    local o = battle.effect(front(me.pos), fx, me.alliance)
    if o then
        o.run_while_dimmed = true
        me.related2 = o
    end
end

return dim.sequence("field/mosquito", 144, function(me: Object, user: Object, t: number)
    if t == 0 then
        dimming.hide_user(user)
        me.pos = user.pos
        -- B6XJ OV9 0x021C77D2 -> OV0 0x0206F3C0: Act[0x38] uses SS MegaMan's sprite when in Star form.
        local is_exe = battle.navi(me.alliance).form.base
        me.sprite:load(if is_exe then BODY else SS_BODY)
        me.sprite:set_flip(me.alliance)
        me.sprite.palette = if is_exe then 4 * me.alliance else 0
        me.sprite.shadow = "ground"
        me.sprite:set_animation(21)
        me.visible = true
        overlay(me, START)
        return
    end
    if not me.visible then
        return
    end
    me.sprite:step()
    if t < 27 then
        return
    end
    local elapsed = t - 27
    local flight = (if me.facing == 1 then 7 - user.panel_x else user.panel_x) * 4
    if elapsed == 0 then
        local arm = me.related2
        if arm and arm.active then
            arm:free()
        end
        me.sprite:set_animation(22)
        overlay(me, FLY)
        battle.play_sound(SUCK)
    end
    if elapsed < flight then
        me.pos = Vec3.new(user.pos.x + elapsed * me.facing * 0x0A_0000, user.pos.y, 0)
        local arm = me.related2
        if arm and arm.active then
            arm.pos = front(me.pos)
        end
        if elapsed % 4 == 0 then
            local x = user.panel_x + (1 + elapsed // 4) * me.facing
            local target = battle.player(1 - me.alliance)
            if target and target.active and target.panel_x == x and target.panel_y == me.panel_y then
                strike.panel(me, x, me.panel_y, me.damage, 0, 2)
                user.hp = math.min(user.max_hp, user.hp + me.damage)
            end
        end
    elseif elapsed == flight then
        local arm = me.related2
        if arm and arm.active then
            arm:free()
        end
        me.pos = user.pos
        me.sprite:set_animation(3)
    elseif elapsed == flight + 16 then
        me.visible = false
        dimming.show_user(user)
    end
end)
