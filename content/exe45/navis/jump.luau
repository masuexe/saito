--!strict
-- BR4J 08024BAC picks action 6A (WoodMan) or 7D (KnightMan) instead of 7.
local collision = require("../rules/collision")
local regions = require("@exelib/regions")
local impact = asset.sound("metal-punch")

type State = { tick: number, to_x: number, to_y: number, from_x: number, from_y: number, lag: number, floating: boolean }

local function begin(me: Object, s: State)
    -- WoodMan waits one tick before takeoff. Keep the destination private
    -- until it is reserved, so an intervening flinch cannot snap to it.
    if not me:can_move() or not me:can_step(s.to_x, s.to_y) or not me:reserve_panel(s.to_x, s.to_y) then
        me:exit_attack()
        return
    end
    me.future_panel_x, me.future_panel_y = s.to_x, s.to_y
    s.from_x, s.from_y = me.panel_x, me.panel_y
    s.floating = me:status("float_shoe")
    me:set_status("moving", true)
    me:set_animation(4)
    s.tick = 1
end

local function jump(id: string, knight: boolean): Action
    return new.action {
        id = id,
        state = { tick = "u16", to_x = "u8", to_y = "u8", from_x = "u8", from_y = "u8", lag = "u8", floating = "bool" },
        update = function(me: Object, s: State)
            local t = s.tick
            if t == 0 then
                begin(me, s)
                return
            end
            if t >= 7 and t <= 41 then
                -- 080BE35E / 080BF542. Integrate before subtracting gravity.
                local dx, dy = me.future_panel_x - s.from_x, me.future_panel_y - s.from_y
                local p = me.pos
                me.pos = Vec3.new(p.x + dx * 0x12492, p.y + dy * 0xAF8A, p.z + 0x88000 - (t - 7) * 0x8000)
                me:set_panel_from_coordinates()
                me:update_collision_panels()
                if t == 7 then
                    me.collision:set_region(nil)
                    me:set_status("float_shoe", true)
                elseif knight and t == 37 then
                    -- Five ticks left. The landing probe has no damage or target mask.
                    battle.hitbox(me, {
                        panel_x = me.future_panel_x, panel_y = me.future_panel_y, z = 0, element = 0,
                        region = regions.single, self_type = collision.breaking, target = collision.nothing,
                        damage = 0, stamina = 0, hit_mod = 0,
                    })
                elseif t == 41 then
                    me:panel_trail(s.from_x, s.from_y)
                    me:snap_to_future_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                    me.collision:set_region(regions.single)
                    me:set_status("float_shoe", s.floating)
                    battle.shake_camera(2, 15)
                    battle.play_sound(impact)
                    me:set_animation(3)
                end
            elseif t == 50 then
                me:set_status("moving", false)
                me:set_status("move_complete", true)
            elseif t == 51 then
                me:set_animation(0)
            elseif t >= 52 + s.lag then
                me:exit_attack()
                return
            end
            s.tick += 1
        end,
    }
end

local wood = jump("operator/wood-jump", false)
local knight = jump("operator/knight-jump", true)

local function start(me: Object, x: number, y: number, lag: number?)
    local end_lag = lag or 0
    local name = battle.navi(me.alliance).navi.id
    if name ~= "woodman" and name ~= "knightman" then
        me:start_move_to(x, y, end_lag)
        return
    end
    if x == 0 or not me:can_move() then return end
    local action = if name == "woodman" then wood else knight
    me:set_attack(action, 4)
    local s = me.attack_state :: State
    s.to_x, s.to_y, s.lag, s.tick = x, y, end_lag, 0
    -- 08024C0C calls KnightMan's handler immediately. WoodMan starts next tick.
    if action == knight then begin(me, s) end
end

return { start = start, wood = wood, knight = knight }
