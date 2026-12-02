--!strict
-- EXE3 Wind / Fan Air Gust projectile (AtkObj 0x1E, A6BE 0x080D9078):
--   - Shared by Wind/Fan chip obstacles (AtkObj 0x2D at 0x080DB4F4) and Heavy stage wind hazard (EffObj 0x0A at 0x080EE8B0).
--   - Sprite `10-0f` (`air-gust`, Shadow::WithSprite), travels at `10 px/t` across opponent panels (`alliance ^ 1`).
--   - Strips opponent Barriers/Auras (`collision.wind_strip`, 0 damage) and pushes (`pulls = false`, `+facing`) or
--     pulls (`pulls = true`, `-facing`) opponent actors by 1 solid unoccupied panel.
--   - Sandstorm interaction (`0x080D9206`): crossing a `"sand"` panel clears it to `"normal"`, switches `10-0f` to
--     `palette = 1`, and upgrades the gust into a 50-damage projectile (`collision.attack`, `sparks.roll`).

local collision = require("../rules/collision")
local element = require("@exelib/element")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local AIR_GUST_SPRITE = asset.sprite("air-gust") -- A6BE 10-0f
local WIND_ELEMENT = element.byte("null", { "wind" })
local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x0F880080
local GUST_SPEED = 0x0A_0000 -- 10 px/tick (`0x080D90F0`)
local SANDSTORM_DAMAGE = 50

export type GustState = {
    pulls: boolean,
    sandstorm: boolean,
    last_pushed_px: number,
}

local AIR_GUST_KIND = new.kind {
    id = "wind/air-gust",
    pool = "attack",
    state = { pulls = "bool", sandstorm = "bool", last_pushed_px = "u8" },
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
            s.last_pushed_px = 0
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.wind_strip, collision.hits_navis, 0)
            me.collision:set_region(regions.single)
            me.collision.hits_while_dimmed = true
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            local s = me.state :: GustState
            if battle.over() or (s.sandstorm and c.hit_flags ~= 0) then
                if s.sandstorm and c.hit_flags ~= 0 then
                    me:hit_spark()
                end
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            -- ROM 0x080D9206..0x080D9268: Sand panel upgrades gust into 50-damage sandstorm!
            if not s.sandstorm then
                local cur = field.panel(me.panel_x, me.panel_y)
                if cur and cur.kind == "sand" then
                    field.overwrite(me.panel_x, me.panel_y, "normal")
                    s.sandstorm = true
                    me.sprite.palette = 1
                    me.element = 0
                    me:set_damage_word(SANDSTORM_DAMAGE)
                    me:reset_collision_types(collision.attack, collision.hits_navis, 0)
                    c:set_hit_effect(sparks.roll)
                    c.hits_while_dimmed = true
                end
            end
            -- Push (Wind) or pull (Fan) enemy actor standing on this panel by 1 solid unoccupied enemy panel.
            if not s.sandstorm and s.last_pushed_px ~= me.panel_x then
                local opp_side = bit32.bxor(me.alliance, 1)
                for _, opp in battle.alive_actors(opp_side) do
                    if opp.panel_x == me.panel_x and opp.panel_y == me.panel_y then
                        s.last_pushed_px = me.panel_x
                        local step_dx = if s.pulls then -me.facing else me.facing
                        local nx = opp.panel_x + step_dx
                        local ny = opp.panel_y
                        if field.valid(nx, ny) then
                            local np = field.panel(nx, ny)
                            if
                                np
                                and np.alliance == opp_side
                                and field.check(nx, ny, SOLID_PANEL, OCCUPIED_PANEL)
                                and opp:can_move()
                            then
                                opp.panel_x = nx
                                opp.future_panel_x, opp.future_panel_y = nx, ny
                                opp:set_coordinates_from_panel()
                            end
                        end
                    end
                end
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, 0)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if not s.sandstorm then
                local pnl = field.panel(me.panel_x, me.panel_y)
                if not pnl or pnl.alliance == me.alliance then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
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
