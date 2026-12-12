--!strict
-- Attack 0x5F is shared by DrillMan (during dimming) and MomQuake (normal play).
local collision = require("../../rules/collision")
local h = require("./helpers")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")

type DrillRubbleState = { vx: number, vz: number, blinking: boolean, timer: number }

local DRILL_RUBBLE_KIND = new.kind {
    id = "navis/drillman-rubble",
    pool = "effect",
    state = { vx = "i32", vz = "i32", blinking = "bool", timer = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.DRILL_BOULDER_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 1, 0xFF
            local s = me.state :: DrillRubbleState
            s.blinking = false
            s.timer = 0
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: DrillRubbleState
            if s.blinking then
                if s.timer == 0 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                s.timer -= 1
                me.visible = bit32.band(s.timer, 2) ~= 0
                me:update_sprite_while_dimmed()
                return
            end
            local nx = int.i32(me.pos.x + s.vx)
            local nz = int.i32(me.pos.z + s.vz)
            s.vz = int.i32(s.vz - 0x00_3000)
            if nz <= 0 then
                me.pos = Vec3.new(nx, me.pos.y, 0)
                s.blinking = true
                s.timer = 10
                me:update_sprite_while_dimmed()
                return
            end
            me.pos = Vec3.new(nx, me.pos.y, nz)
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local function spawn_boulder_rubble(boulder: Object, hit_target: boolean)
    battle.play_sound(if hit_target then h.BOULDER_HIT_SOUND else h.BOULDER_LAND_SOUND)
    local specs: { { number } } = { { 0x00_8000, 0x02_8000 }, { -0x00_8000, 0x03_0000 } }
    for _, sp in specs do
        local r = battle.spawn(DRILL_RUBBLE_KIND)
        if r then
            r.alliance = boulder.alliance
            r.pos = Vec3.new(boulder.pos.x, boulder.pos.y, math.max(0x01_0000, boulder.pos.z))
            r.run_while_dimmed = boulder.run_while_dimmed
            local rs = r.state :: DrillRubbleState
            rs.vx = sp[1] * (if boulder.alliance == 0 then 1 else -1)
            rs.vz = sp[2]
        end
    end
end

type BoulderState = { vz: number }

local DRILL_BOULDER_KIND = new.kind {
    id = "navis/drillman-boulder",
    pool = "attack",
    state = { vz = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(h.DRILL_BOULDER_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0xA0_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            local c = me.collision
            c.hits_while_dimmed = me.run_while_dimmed
            c.element = 0
            c.hit_effect = sparks.roll
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:set_region(nil)
            c:present()
            ;(me.state :: BoulderState).vz = 0
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                spawn_boulder_rubble(me, true)
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: BoulderState
            s.vz = int.i32(s.vz + 0x00_1000)
            local nz = int.i32(me.pos.z - s.vz)
            if nz <= 0 then
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                if field.solid(me.panel_x, me.panel_y) then
                    spawn_boulder_rubble(me, false)
                else
                    h.dim_effect(me.pos, h.CLAW_OUT_FX)
                end
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.pos = Vec3.new(me.pos.x, me.pos.y, nz)
            if nz < 0x1E_0000 then
                c:set_region(regions.single)
            end
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

return DRILL_BOULDER_KIND
