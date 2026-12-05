--!strict
-- EXE3 Wind / Fan Air Gust projectile (AtkObj 0x1E, A6BE 0x080D9078):
--   - Shared by Wind/Fan chip obstacles (AtkObj 0x2D at 0x080DB4F4) and Heavy stage wind hazard (EffObj 0x0A at 0x080EE8B0).
--   - Sprite `10-0f` (`air-gust`, Shadow::WithSprite), travels at `10 px/t` across opponent panels (`alliance ^ 1`).
--   - Strips opponent Barriers/Auras (`collision.wind_strip`, 0 damage) and pushes (`pulls = false`, `+facing`) or
--     pulls (`pulls = true`, `-facing`) opponent actors by 1 solid unoccupied panel.
--   - Sandstorm interaction (`0x080D9206`): crossing a `"sand"` panel clears it to `"normal"`, switches `10-0f` to
--     `palette = 1`, and upgrades the gust into a 50-damage projectile (`collision.attack`, `sparks.roll`).

local collision = require("../rules/collision")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local AIR_GUST_SPRITE = asset.sprite("air-gust") -- A6BE 10-0f
local WIND_ELEMENT = 5 -- A6BE 0x080D9118 / 0x03007060: element 5 bypasses Guard without stripping Barriers!
local GUST_SPEED = 0x0A_0000 -- 10 px/tick (`0x080D90F0`)
local SANDSTORM_DAMAGE = 50
local OBSTACLE_HIT_MASK = 0x30800000

export type GustState = {
    pulls: boolean,
    sandstorm: boolean,
}

local function maybe_upgrade_sandstorm(me: Object, s: GustState)
    if s.sandstorm then
        return
    end
    local cur = field.panel(me.panel_x, me.panel_y)
    if cur and cur.kind == "sand" then
        field.overwrite(me.panel_x, me.panel_y, "normal")
        s.sandstorm = true
        me.sprite.palette = 1
        me.element = 0
        me:set_damage_word(SANDSTORM_DAMAGE)
        me:reset_collision_types(collision.attack, collision.hits_navis, 0)
        me.collision:set_hit_effect(sparks.roll)
    end
end

local AIR_GUST_KIND = new.kind {
    id = "wind/air-gust",
    pool = "attack",
    state = { pulls = "bool", sandstorm = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: GustState
            me.visible = true
            local sprite = me.sprite
            sprite:load(AIR_GUST_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            -- ROM 0x080D90D0: hflip = alliance ^ param (param = 0 Wind, 1 Fan).
            sprite:set_flip(bit32.bxor(me.alliance, if s.pulls then 1 else 0))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local move_dir = if s.pulls then -me.facing else me.facing
            me.vel = Vec3.new(move_dir * GUST_SPEED, 0, 0)
            me.element = WIND_ELEMENT
            s.sandstorm = false
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM 0x080D9134: row 0x4A (`wind_push`, Wind) / row 0x4B (`wind_pull`, Fan) with `element = 5` (NO wind_strip, never pushes obstacles!).
            local self_coll = if s.pulls then collision.wind_pull else collision.wind_push
            me:setup_collision(self_coll, collision.hits_navis, 0)
            maybe_upgrade_sandstorm(me, s)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            local s = me.state :: GustState
            local hit_obstacle = bit32.btest(c.hit_flags, OBSTACLE_HIT_MASK)
            if battle.over() or hit_obstacle or (s.sandstorm and c.hit_flags ~= 0) then
                if s.sandstorm and c.hit_flags ~= 0 then
                    me:hit_spark()
                end
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            -- ROM 0x080D9206..0x080D9268: Sand panel upgrades gust into 50-damage sandstorm!
            maybe_upgrade_sandstorm(me, s)
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, 0)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local pnl = field.panel(me.panel_x, me.panel_y)
            if not pnl or pnl.alliance == me.alliance then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_collision_panels()
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local air_gust = {}

air_gust.kind = AIR_GUST_KIND

function air_gust.spawn(
    panel_x: number,
    panel_y: number,
    alliance: number,
    flip: number,
    pulls: boolean,
    run_while_dimmed: boolean
): Object?
    local g = battle.spawn(AIR_GUST_KIND)
    if not g then
        return nil
    end
    g.panel_x, g.panel_y = panel_x, panel_y
    g.alliance, g.flip = alliance, flip
    g.run_while_dimmed = run_while_dimmed
    ;(g.state :: GustState).pulls = pulls
    return g
end

return air_gust
