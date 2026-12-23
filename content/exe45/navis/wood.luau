--!strict
local panels = require("@exelib/panels")
local regions = require("@exelib/regions")
local flying = require("../objects/flying_shot")
local sparks = require("../lib/sparks")
local tower = require("../chips/woodman/tower")
local warning = require("./warning")
local land = asset.sound("metal-punch")
local gun = asset.sound("wood-gun")

-- BR4J 080BE688 checks ownership alone. A hole still gets a warning,
-- then the tower checks for solid ground just before it rises.
local function forest(me: Object)
    local count = 3 + bit32.band(battle.rng_positive(), 1)
    local left = me.alliance == 0
    local list = panels.filtered_except(me, if left then 0x20 else 0, if left then 0 else 0x20, me.alliance)
    local n = #list
    if n == 0 then return end
    panels.shuffle(list, n, n)
    local enemy = battle.player(1 - me.alliance)
    if n > 3 and enemy then
        local p = panels.pack(enemy.panel_x, enemy.panel_y)
        local i = table.find(list, p)
        if i then list[1], list[i] = p, list[1] end
    end
    for i = math.min(n, count), 1, -1 do
        local x, y = panels.x(list[i]), panels.y(list[i])
        tower.spawn(me, x, y, 4, i == 1, me.attack_damage)
        warning.panel(me, x, y, 70)
    end
end

-- 080BE4B0, action 6B. The operator callback 080B9C78 returns the
-- current square. This high leap has its own arc and landing pose.
local jump = new.action {
    id = "operator/forest/action",
    state = { tick = "u8", floating = "bool" },
    update = function(me: Object, s: { tick: number, floating: boolean })
        if me.step_init == 0 then
            if me:status("moving") or me:status("sliding") or me:status("immobilized") then
                me:exit_attack(true)
                return
            end
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me:reserve_panel(me.panel_x, me.panel_y)
            me:set_status("moving", true)
            me:set_status("using_action", true)
            me:set_animation(4)
            s.floating = me:status("float_shoe")
            s.tick = 0
            me.step_init = 4
        end
        local t = s.tick
        if t >= 7 and t <= 60 then
            local p = me.pos
            me.pos = Vec3.new(p.x, p.y, p.z + (27 - (t - 7)) * 0x1_0000)
            if t == 7 then
                me.collision:set_region(nil)
                me:set_status("float_shoe", true)
            elseif t == 33 then
                me:set_animation(15)
            elseif t == 60 then
                me:snap_to_future_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me.collision:set_region(regions.single)
                me:set_status("float_shoe", s.floating)
                me:set_status("moving", false)
                me:set_status("move_complete", true)
                battle.shake_camera(2, 15)
                battle.play_sound(land)
                me:set_animation(7)
            end
        elseif t == 67 then
            -- 08-0C animation 7 lasts 1 + 3 + 3 steps.
            me:set_animation(10)
        elseif t == 68 then
            me:open_counter_window(20)
        elseif t == 79 then
            forest(me)
        elseif t == 89 then
            me:exit_attack(true)
            return
        end
        s.tick += 1
    end,
}

-- 080BE764, action 6C. Parameter 4 indexes 080BE824 for flying
-- shot 1C (08095B6C). The volley counter itself starts at three.
local round = flying.variant {
    hit_mod = 0, element = 4, spark = sparks.plain, sprite = asset.sprite("wood-round"),
    shadow = true, range = 8, speed = 0x4_0000,
}
local leaves = new.action {
    id = "operator/leaves/action",
    state = { tick = "u8" },
    update = function(me: Object, s: { tick: number })
        if me.step_init == 0 then
            me:set_status("using_action", true)
            me:open_counter_window(20)
            s.tick = 0
            me.step_init = 4
        end
        local t = s.tick
        if t < 11 then
            -- Keep the first frame loaded throughout the wind-up.
            me:set_animation(18)
        elseif t == 11 or t == 28 or t == 45 then
            local p = me.pos
            flying.launch(me, Vec3.new(p.x + me.facing * 0x20_0000, p.y, 0x20_0000), round, me.attack_damage)
            battle.play_sound(gun)
            me:set_animation(18)
        elseif t == 56 then
            me:exit_attack(true)
            return
        end
        s.tick += 1
    end,
}

return { forest = jump, leaves = leaves }
