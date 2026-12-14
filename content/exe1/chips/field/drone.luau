--!strict
-- Atk39. Each leg ends at a panel center.
local strike = require("../../lib/strike")
local collision = require("../../rules/collision")
local sparks = require("../../lib/sparks")
local drain = require("../../lib/drain")
local regions = require("@exelib/regions")
local SPRITE = asset.sprite("remobit")
local ZAP = asset.sound("remobit")
local CRACK = asset.sound("panel-crack")
-- One setup tick loads the 30-frame windup.
local WINDUP = 1 + 30
local SPEED = { 0x4CCC, 0x8000, 0xB333 }
local SWEEP = { { 1, 0 }, { 0, 1 }, { -1, 0 }, { 0, 1 }, { 1, 0 }, { 0, -1 }, { -1, 0 }, { 0, -1 } }
local PERIMETER = { { 0, 1 }, { -1, 0 }, { 0, -1 }, { 1, 0 } }

type State = { tier: number, leg: number, dx: number, dy: number, tx: number, ty: number }

-- All three paths can fly over holes or a partially stolen column.
local function allowed(side: number, x: number, y: number): boolean
    if not field.valid(x, y) then
        return false
    end
    for row = 1, 3 do
        local p = field.panel(x, row)
        if p and p.alliance ~= side then
            return true
        end
    end
    return false
end

local function next_tile(me: Object, s: State)
    local x, y = me.panel_x, me.panel_y
    if s.tier == 2 then
        -- Zigzag down and up successive columns, reversing at each edge.
        if allowed(me.alliance, x, y + s.dy) then
            s.tx, s.ty = x, y + s.dy
            return
        end
        s.dy = -s.dy
        if not allowed(me.alliance, x + s.dx, y) then
            s.dx = -s.dx
        end
        if allowed(me.alliance, x + s.dx, y) then
            s.tx, s.ty = x + s.dx, y
        else
            s.tx, s.ty = x, y + s.dy
        end
        return
    end
    local path = if s.tier == 1 then SWEEP else PERIMETER
    -- Tiers 1 and 3 dispatch one route entry per tick, including a
    -- blocked direction at a corner (AREE 0807624C / 080764AC).
    local dir = path[1 + s.leg]
    local nx, ny = x + dir[1] * me.facing, y + dir[2]
    local valid = allowed(me.alliance, nx, ny)
    if not valid or (s.tier == 1 and dir[2] ~= 0) then
        s.leg = (s.leg + 1) % #path
    end
    if valid then
        s.tx, s.ty = nx, ny
    else
        s.tx, s.ty = x, y
    end
end

-- Atk39_CanStrike (`AREE 0x08076632`): solid enemy-owned panel with neither own player nor any obstacle.
local function can_strike(side: number, x: number, y: number): boolean
    local panel = field.panel(x, y)
    if not panel or panel.alliance == side or not field.solid(x, y) then
        return false
    end
    local owner = battle.player(side)
    if owner and owner.active and owner.panel_x == x and owner.panel_y == y then
        return false
    end
    return not bit32.btest(field.flags(x, y), 0x3080_0000)
end

-- Eff2A_RemobitZap: anim 1 (1f) -> anim 2 (3f) -> strike + anim 3 (2f), unflipped.
local zap = new.kind {
    id = "field/bolt",
    pool = "effect",
    update = function(me: Object)
        if battle.over() then
            me:destroy()
            return
        end
        if me.lifecycle == "init" then
            me.sprite:load(SPRITE)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(0)
            me.sprite:set_animation(1)
            me.visible = true
            me.timer = 0
            battle.play_sound(ZAP)
            me:set_lifecycle("update")
        else
            me.sprite:step()
            me.timer += 1
            if me.timer == 1 then
                me.sprite:set_animation(2)
            elseif me.timer == 4 then
                me.sprite:set_animation(3)
                local x, y = me.panel_x, me.panel_y
                if can_strike(me.alliance, x, y) then
                    if strike.occupied(x, y) then
                        if me:create_collision() then
                            me.element = 3
                            me:setup_collision(collision.attack, collision.enemy_only, 2)
                            me.collision:set_region(regions.single)
                            me.collision:set_hit_effect(sparks.elec)
                            me.collision.panel_x, me.collision.panel_y = x, y
                            me.collision:present()
                        end
                    elseif field.break_empty(x, y) then
                        battle.play_sound(CRACK)
                    end
                end
            elseif me.timer == 5 then
                if me.has_collision then
                    me.collision:remove()
                    drain(me)
                    me:hit_spark()
                end
            elseif me.timer >= 6 then
                me:destroy()
            end
        end
    end,
}

local function lightning(me: Object, _s: State)
    local x, y = me.panel_x, me.panel_y
    if not can_strike(me.alliance, x, y) then
        return
    end
    local o = battle.spawn(zap, me.pos)
    if o then
        o.alliance, o.flip = me.alliance, me.flip
        o.panel_x, o.panel_y = x, y
        o:set_damage_word(me.damage)
    end
end

local drone = new.kind {
    id = "field/drone",
    pool = "attack",
    state = { tier = "u8", leg = "u8", dx = "i8", dy = "i8", tx = "u8", ty = "u8" },
    update = function(me: Object)
        local tower = me.related1
        if not tower or not tower.active or tower.related1 ~= me or battle.over() then
            me:free()
            return
        end
        local s = me.state :: State
        if me.lifecycle == "init" then
            me.sprite:load(SPRITE)
            me.sprite.palette = 2 * (s.tier - 1)
            me.sprite:set_animation(0)
            me.sprite:set_flip(1 - me.alliance)
            me.sprite.shadow = "ground"
            me.visible = true
            me.panel_x, me.panel_y = if me.alliance == 0 then 6 else 1, 1
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x28_0000)
            me:set_lifecycle("update")
            s.dx, s.dy = -me.facing, 1
            -- Atk39 displays the initial height before the first 1px descent.
            return
        end
        me.sprite:step()
        if me.action == 0 then
            me.pos = Vec3.new(me.pos.x, me.pos.y, me.pos.z - 0x10000)
            if me.pos.z == 0 then
                me:set_action(8)
                me.timer = WINDUP
            end
        elseif me.action == 4 then
            next_tile(me, s)
            if s.tx ~= me.panel_x or s.ty ~= me.panel_y then
                me:set_action(16)
            end
        elseif me.action == 16 then
            local tx, ty = field.center(s.tx, s.ty)
            local speed = SPEED[s.tier]
            local x = me.pos.x + math.clamp(tx - me.pos.x, -speed, speed)
            local y = me.pos.y + math.clamp(ty - me.pos.y, -speed, speed)
            me.pos = Vec3.new(x, y, 0)
            if x == tx and y == ty then
                me.panel_x, me.panel_y = s.tx, s.ty
                me:set_action(8)
                me.timer = WINDUP
            end
        else
            me.timer -= 1
            if me.timer == 0 then
                if me.action == 8 then
                    lightning(me, s)
                    me:set_action(12)
                    me.timer = 30
                else
                    me:set_action(4)
                end
            end
        end
    end,
}

return function(tower: Object, tier: number)
    local o = battle.spawn(drone, tower.pos)
    if o then
        o.related1, tower.related1 = tower, o
        o.alliance, o.flip = tower.alliance, tower.flip
        o:set_damage_word(tower.damage)
        o.state.tier = tier
    end
end
