--!strict
-- GutsMan's Controller-3 Machine Gun projectile (BR4J 0x080AA4BC, Attack 0xB6 row 0 at 0x080AA4AC):
-- speed = 0x13_0000, highlight = true, limit = 2. Unlike Attack 0x0B (`flying-shot`), Attack 0xB6
-- records its spawn column `start_x` (0x080AA530) and only terminates on crossing a panel center
-- once `|panel_x - start_x| >= 2` (0x080AA598..0x080AA5A8), covering all 3 panels ahead
-- (`owner.x + 1..3`) before dissipating at `start_x + 2 * facing`.
local collision = require("../rules/collision")
local sparks = require("../lib/sparks")

local rounds = asset.sprite("machine-round")
local machine_end = new.effect { sprite = rounds, anim = 1, palette = 0, steps = 5 }

local function finish_machine_round(me: Object)
    me.visible = false
    me.collision:set_region(nil)
    me:set_lifecycle("destroy")
end

local function tick_machine_round(me: Object)
    local s = me.state :: { start_x: number }
    local c = me.collision
    c:remove()
    me:hit_spark()
    if c.hit_flags ~= 0 then
        finish_machine_round(me)
    else
        local cx, cy = field.center(me.panel_x, me.panel_y)
        local p = me.pos
        local x = int.i32(p.x + me.vel.x)
        me.pos = Vec3.new(x, p.y, p.z)
        if field.passed(x, p.x, cx, me.alliance) and math.abs(me.panel_x - s.start_x) >= 2 then
            battle.effect(Vec3.new(cx, cy, p.z), machine_end)
            finish_machine_round(me)
        else
            me:set_panel_from_coordinates()
            me:update_collision_panels()
            if not field.valid(me.panel_x, me.panel_y) then
                finish_machine_round(me)
            end
        end
    end
    c:present()
    me:highlight_collision_panels()
end

local machine_round = new.kind {
    id = "operator/machine-round",
    pool = "attack",
    state = { start_x = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local look = me.sprite
            look:load(rounds)
            look.shadow = "with_sprite"
            me.anim = 0
            me.anim_loaded = 0xFF
            me.visible = true
            look:set_flip(bit32.bxor(me.alliance, me.flip))
            me.element = 0
            me:set_panel_from_coordinates()
            local s = me.state :: { start_x: number }
            s.start_x = me.panel_x
            me.vel = Vec3.new(me.facing * 0x13_0000, 0, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            local c = me.collision
            c:set_hit_effect(sparks.plain)
            c:present()
            me:set_lifecycle("update")
            tick_machine_round(me)
        elseif l == "update" then
            tick_machine_round(me)
        else
            me:destroy()
            return
        end
        me:update_sprite()
    end,
}

local function launch(me: Object, x: number, y: number)
    if not field.valid(x, y) then
        return
    end
    local cx, cy = field.center(x, y)
    local o = battle.spawn(machine_round, Vec3.new(cx, cy, 0x1C_0000))
    if o then
        o:set_damage_word(me.attack_damage)
        o.alliance = me.alliance
    end
end

return { launch = launch }
