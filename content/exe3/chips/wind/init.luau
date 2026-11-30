--!strict
-- EXE3 Wind (0x08F) and Fan (0x090) (ROM-verified against A6BE Dim 5 0x080F8F3C -> AtkObj 0x2D 0x080DB4F4 -> AtkObj 0x1E 0x080D9078):
--   - Controller (`0x080F8FA4`): plays `0x92` (`appear`) + `14-09` anim 1 flash, waits 2t, spawns 80-HP `FAN_KIND`
--     (`04-0b` pal 0 Wind / pal 1 Fan, 6000t life, class 1, `flip = alliance ^ 1`) if solid unoccupied else `14-09` anim 0,
--     then waits 30t (`0x1E`) before undimming.
--   - `FAN_KIND` (`0x080DB614`): plays `0xEF` (`nrthwind`) on entry, waits 4t, then cycles rows `3 -> 2 -> 1` every 12t (`0x0C`),
--     switching `04-0b` to `anim = 1` (10t loop) and firing an `AIR_GUST` (`10-0f` `air-gust`, `10 px/t`) across enemy panels:
--       * Strips opponent Barriers/Auras (`collision.wind_strip`) and pushes (Wind, `+facing`) or pulls (Fan, `-facing`) actors!
--       * Sandstorm interaction (`0x080D9206`): crossing a `"sand"` panel clears it to `"normal"`, switches `10-0f` to `palette = 1`,
--         and upgrades the gust into a 50-damage projectile (`collision.attack`, `sparks.roll`)!
--   - Destroy (`0x080DB6AC`): plays `0x76` (`hit-bomb`) + `14-00` anim 0 (`steps = 27`).

local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local element = require("@exelib/element")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local WIND_FAN_SPRITE = asset.sprite("wind-fan") -- A6BE 04-0b
local AIR_GUST_SPRITE = asset.sprite("air-gust") -- A6BE 10-0f
local APPEAR_FLASH_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 1, palette = 0, steps = 4 }
local VANISH_FLASH_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 4 }
local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 }

local WIND_SOUND = asset.sound("nrthwind") -- A6BE 0xEF
local APPEAR_SOUND = asset.sound("appear") -- A6BE 0x92
local BLAST_SOUND = asset.sound("hit-bomb") -- A6BE 0x76

local WIND_ELEMENT = element.byte("null", { "wind" })
local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x0F880080
local GUST_SPEED = 0x0A_0000 -- 10 px/tick (`0x080D910C`)
local SANDSTORM_DAMAGE = 50

type GustState = {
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
            -- ROM 0x080D90DC: hflip = alliance ^ param (param = 0 Wind, 1 Fan).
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
                                opp:update_collision_panels()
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

local function find_gust_start_col(side: number, row_y: number, pulls: boolean): number?
    local opp_side = bit32.bxor(side, 1)
    if not pulls then
        -- Wind: start at front-most enemy panel in `row_y` and blow toward back edge.
        local start_x = if side == 0 then 1 else 6
        local step_x = if side == 0 then 1 else -1
        local x = start_x
        for _ = 1, 6 do
            local p = field.panel(x, row_y)
            if p and p.alliance == opp_side then
                return x
            end
            x += step_x
        end
    else
        -- Fan: start at back-most enemy panel in `row_y` and pull toward WindBox/Fan.
        local start_x = if side == 0 then 6 else 1
        local step_x = if side == 0 then -1 else 1
        local x = start_x
        for _ = 1, 6 do
            local p = field.panel(x, row_y)
            if p and p.alliance == opp_side then
                return x
            end
            x += step_x
        end
    end
    return nil
end

type FanState = { pulls: boolean, wait: number, row: number }

local function fan_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    battle.play_sound(BLAST_SOUND)
    battle.effect(me.pos, BLAST_FX)
    me.visible = false
    me:set_lifecycle("destroy")
end

local FAN_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
        me.anim, me.anim_loaded = 0, 0xFF
        battle.play_sound(WIND_SOUND)
        local s = me.state :: FanState
        s.wait = 4
        s.row = 3
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = fan_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.slide,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        local s = me.state :: FanState
        if s.wait > 0 then
            s.wait -= 1
            return
        end
        local row_y = s.row
        s.row = if row_y <= 1 then 3 else row_y - 1
        local gx = find_gust_start_col(me.alliance, row_y, s.pulls)
        if gx then
            local g = battle.spawn(AIR_GUST_KIND)
            if g then
                g.panel_x, g.panel_y = gx, row_y
                g.alliance, g.flip = me.alliance, me.flip
                g.run_while_dimmed = true
                ;(g.state :: GustState).pulls = s.pulls
            end
            me.anim = 1
            s.wait = 12
        end
    end,
}

local FAN_KIND = new.kind {
    id = "wind/fan-object",
    pool = "attack",
    state = { pulls = "bool", wait = "u8", row = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local s = me.state :: FanState
            local sprite = me.sprite
            sprite:load(WIND_FAN_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = if s.pulls then 1 else 0
            me.anim, me.anim_loaded = 0, 0xFF
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 80, 80
            me.timer = 6000
            s.wait = 4
            s.row = 3
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me)
            me:hit_spark()
            obstacle.tick_lifetime(me)
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = FAN_ACTIONS[a]
                if fn then
                    fn(me)
                end
            end
            me:update_sprite()
            if me.has_collision then
                me.collision:present()
            end
        else
            me:destroy()
        end
    end,
}

type CtrlState = { pulls: boolean, tx: number, ty: number }

local WIND_CTRL = new.kind {
    id = "wind/controller",
    pool = "effect",
    state = { pulls = "bool", tx = "i8", ty = "i8" },
    update = dimming_chips.phases {
        name = "Wind",
        effect = function(me: Object)
            local s = me.state :: CtrlState
            if me.phase_init == 0 then
                local user = me.related1
                local px = if user then user.panel_x else me.panel_x
                local py = if user then user.panel_y else me.panel_y
                local dir = if user then user.facing else (if me.alliance == 0 then 1 else -1)
                local tx, ty = px + dir, py
                s.tx, s.ty = tx, ty
                battle.play_sound(APPEAR_SOUND)
                if field.valid(tx, ty) then
                    local cx, cy = field.center(tx, ty)
                    battle.effect(Vec3.new(cx, cy, 0x10_0000), APPEAR_FLASH_FX)
                end
                me.timer = 2
                me.phase_init = 4
                return
            elseif me.phase_init == 4 then
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t > 0 then
                    return
                end
                local tx, ty = s.tx, s.ty
                if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                    local o = battle.spawn(FAN_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance = me.alliance
                        o.run_while_dimmed = true
                        ;(o.state :: FanState).pulls = s.pulls
                        obstacle.register(o, me.alliance, 1)
                    end
                elseif field.valid(tx, ty) then
                    local cx, cy = field.center(tx, ty)
                    battle.effect(Vec3.new(cx, cy, 0x10_0000), VANISH_FLASH_FX)
                end
                me.timer = 30
                me.phase_init = 8
                return
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function wind_hook(pulls: boolean): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(WIND_CTRL, user, spec)
        if o then
            local st = o.state :: CtrlState
            st.pulls = pulls
        end
        return o
    end
end

local wind: Chip = {
    codes = { "A", "E", "H", "O", "S", "*" },
    element = "null",
    family = "wind",
    class = "standard",
    rarity = 0,
    mb = 14,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = wind_hook(false),
}

local fan: Chip = {
    codes = { "A", "G", "L", "R", "T", "*" },
    element = "null",
    family = "wind",
    class = "standard",
    rarity = 0,
    mb = 14,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = wind_hook(true),
}

return {
    wind = wind,
    fan = fan,
}
