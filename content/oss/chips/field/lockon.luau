--!strict
-- Atk59 and Atk53. The cursor follows the target after locking on.
-- The turret samples that position once per shot, ten ticks before impact.
local slot = require("./slot")
local strike = require("../../lib/strike")
local effects = require("../../lib/effects")
local TURRET, CURSOR = asset.sprite("turret"), asset.sprite("reticle")
local GUN = asset.sprite("machine-gun")
local WARP = new.effect { id = "field/appear", sprite = asset.sprite("warp-beam"), anim = 3, palette = 0, steps = 4 }
local HIT = new.effect { id = "field/shot", sprite = asset.sprite("lockon-hit"), anim = 0, palette = 0, steps = 14 }
local LOCK, STEP, SHOT = asset.sound("lockon"), asset.sound("reticle"), asset.sound("machine-gun")
local BOOM = asset.sound("hit-bomb")
local PERIOD = { 15, 12, 9 }
type Scan = { dx: number, dy: number, age: number }
type State = { tier: number, age: number, shots: number, tx: number, ty: number }

-- Reticle movement uses the opponent's columns/rows even across holes
-- and partially stolen territory.
local function can_visit(me: Object, x: number, y: number, horizontal: boolean): boolean
    if not field.valid(x, y) then
        return false
    end
    for i = 1, if horizontal then 3 else 6 do
        local p = if horizontal then field.panel(x, i) else field.panel(i, y)
        if p and p.alliance ~= me.alliance then
            return true
        end
    end
    return false
end

local function hop(me: Object, s: Scan)
    local x, y = me.panel_x, me.panel_y
    if can_visit(me, x + s.dx, y, true) then
        me.panel_x += s.dx
    else
        s.dx = -s.dx
        if not can_visit(me, x, y + s.dy, false) then
            s.dy = -s.dy
        end
        if can_visit(me, x, y + s.dy, false) then
            me.panel_y += s.dy
        elseif can_visit(me, x + s.dx, y, true) then
            me.panel_x += s.dx
        end
    end
    me:set_coordinates_from_panel()
    battle.play_sound(STEP)
end

local cursor = new.kind {
    id = "field/reticle",
    pool = "attack",
    state = { dx = "i8", dy = "i8", age = "u16" },
    update = function(me: Object)
        local tower = me.related1
        local target = battle.player(1 - me.alliance)
        if not tower or not tower.active or tower.related1 ~= me or not target or not target.active or battle.over() then
            me:free()
            return
        end
        local s = me.state :: Scan
        local period = PERIOD[tower.state.tier]
        if me.lifecycle == "init" then
            me.sprite:load(CURSOR)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_animation(1)
            me.visible = true
            me.panel_x, me.panel_y = tower.panel_x, tower.panel_y
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x04_0000)
            s.dx, s.dy = me.facing, 1
            me.timer = 20
            me:set_lifecycle("update")
        end
        me.sprite:step()
        if me.action == 8 then
            me.panel_x, me.panel_y = target.panel_x, target.panel_y
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x04_0000)
            if me.sprite.steps == 8 then
                me.sprite:set_animation(0)
            end
            return
        end
        s.age += 1
        me.timer -= 1
        if me.action == 0 then
            me.pos = Vec3.new(me.pos.x + me.facing * 0x02_0000, me.pos.y, 0x04_0000)
            if me.timer ~= 0 then
                return
            end
            me.panel_x += me.facing
            if not field.valid(me.panel_x, me.panel_y) then
                tower.related1 = nil
                me:free()
                return
            end
            if not can_visit(me, me.panel_x, me.panel_y, true) then
                me.timer = 20
                return
            end
            me:set_action(4)
            me.timer = period
        elseif s.age >= 300 then
            tower.related1 = nil
            me:free()
            return
        elseif me.timer == 0 then
            hop(me, s)
            me.timer = period
        end
        if me.action ~= 0 and me.panel_x == target.panel_x and me.panel_y == target.panel_y then
            me.sprite:set_animation(2)
            me:set_action(8)
            battle.play_sound(LOCK)
        end
    end,
}

local gun = new.kind {
    id = "field/gun",
    pool = "effect",
    update = function(me: Object)
        local tower = me.related1
        if not tower or not tower.active or tower.related2 ~= me or tower.action ~= 16 then
            me:free()
            return
        end
        if me.lifecycle == "init" then
            me.sprite:load(GUN)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(1 - tower.alliance)
            me.sprite:set_animation(0)
            me.visible = true
            me:set_lifecycle("update")
        end
        me.sprite:step()
    end,
}

local function shoot(me: Object, s: State, sight: Object)
    strike.panel(me, s.tx, s.ty, me.damage, 0, 2)
    strike.effect(s.tx, s.ty, HIT, me.alliance)
    battle.play_sound(SHOT)
    s.tx, s.ty = sight.panel_x, sight.panel_y
    s.shots -= 1
    if s.shots == 0 then
        me.related1, me.related2 = nil, nil
        me.sprite:set_animation(1)
        me:set_action(20)
        me.timer = 16
    else
        me.timer = 10
    end
end

local turret = new.kind {
    id = "field/turret",
    pool = "attack",
    state = { tier = "u8", age = "u16", shots = "u8", tx = "u8", ty = "u8" },
    update = function(me: Object)
        local s = me.state :: State
        if battle.over() then
            slot.release(me)
            return
        end
        if me.lifecycle == "init" then
            me.sprite:load(TURRET)
            me.sprite.shadow = "ground"
            me.sprite:set_flip(1 - me.alliance)
            me.sprite.palette = s.tier - 1
            me.sprite:set_animation(0)
            me.visible = true
            me.timer = 60
            me:set_lifecycle("update")
            battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x08_0000), WARP, me.alliance)
            slot.arm(me, 10)
            return
        end
        me.sprite:step()
        s.age += 1
        if slot.broken(me) or s.age >= 3000 then
            battle.effect(me.pos, effects.deletion, me.alliance)
            battle.play_sound(BOOM)
            slot.release(me)
            return
        end
        me.collision:present()
        local sight = me.related1
        if me.action == 0 then
            me.timer -= 1
            if me.timer == 0 then
                local o = battle.spawn(cursor, me.pos)
                if o then
                    o.alliance, o.flip = me.alliance, me.flip
                    o.related1, me.related1 = me, o
                end
                me:set_action(4)
            end
            return
        elseif me.action == 4 then
            if not sight or not sight.active then
                me:set_action(0)
                me.timer = 60
            elseif sight.action == 8 then
                me.sprite:set_animation(1)
                me:set_action(8)
                me.timer = 16
            end
            return
        end
        me.timer -= 1
        if me.action == 8 or me.action == 20 then
            local dz = if me.action == 8 then 0x10000 else -0x10000
            me.pos = Vec3.new(me.pos.x, me.pos.y, me.pos.z + dz)
        end
        if me.timer ~= 0 then
            return
        end
        if me.action == 20 or not sight or not sight.active then
            me.sprite:set_animation(0)
            me:set_action(0)
            me.timer = 60
            me:set_coordinates_from_panel()
        elseif me.action == 8 then
            me:set_action(12)
            me.timer = 30
        elseif me.action == 12 then
            me.sprite:set_animation(2)
            me:set_action(16)
            s.tx, s.ty, s.shots = sight.panel_x, sight.panel_y, 10
            me.timer = 10
            local o = battle.spawn(gun, me.pos)
            if o then
                o.related1, me.related2 = me, o
            end
        else
            shoot(me, s, sight)
        end
    end,
}

return function(tier: number): DimHook
    return slot.in_front("lockon", turret, tier, 21, 96)
end
