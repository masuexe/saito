--!strict
-- EXE3 Wind (0x08F) and Fan (0x090) (ROM-verified against A6BE Dim 5 0x080F8F3C -> AtkObj 0x2D 0x080DB4F4 -> AtkObj 0x1E 0x080D9078):
--   - Controller (`0x080F8FA4`): plays `0x92` (`appear`) + `14-09` anim 1 flash, waits 2t, spawns 80-HP `FAN_KIND`
--     (`04-0b` pal 0 Wind / pal 1 Fan, 6000t life, class 1, `flip = alliance ^ 1`) if solid unoccupied else `14-09` anim 0,
--     then waits 30t (`0x1E`) before undimming.
--   - `FAN_KIND` (`0x080DB614`): plays `0xEF` (`nrthwind`) on entry, waits 1t (`0x080DB4EC`), then cycles rows `2 -> 1 -> 3` every 12t (`0x0C`),
--     switching `04-0b` to `anim = 1` (10t loop) and firing an `AIR_GUST` (`10-0f` `air-gust`, `10 px/t`) across enemy panels:
--       * Pushes (`Wind`, `collision.pushing`) or pulls (`Fan`, `collision.push_back`) actors (`element = 5`, does NOT strip Barriers/Auras)!
--       * Sandstorm interaction (`0x080D9206`): crossing a `"sand"` panel clears it to `"normal"`, switches `10-0f` to `palette = 1`,
--         and upgrades the gust into a 50-damage projectile (`collision.attack`, `sparks.roll`)!
--   - Destroy (`0x080DB6AC`): plays `0x76` (`hit-bomb`) + `14-00` anim 0 (`steps = 27`).

local air_gust = require("../objects/air_gust")
local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local regions = require("@exelib/regions")

local WIND_FAN_SPRITE = asset.sprite("wind-fan") -- A6BE 04-0b
local WIND_LINES_SPRITE = asset.sprite("wind-lines") -- A6BE 10-0e
local APPEAR_FLASH_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 1, palette = 0, steps = 4 }
local VANISH_FLASH_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 4 }
local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 }

local WIND_SOUND = asset.sound("nrthwind") -- A6BE 0xEF
local APPEAR_SOUND = asset.sound("appear") -- A6BE 0x92
local BLAST_SOUND = asset.sound("hit-bomb") -- A6BE 0x76

local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x3F880080
local OBSTACLE_MASK = 0x30800000

local WIND_LINES_KIND = new.kind {
    id = "wind/wind-lines",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(WIND_LINES_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local owner = me.related1
            if battle.over() or not owner or not owner.active or owner.lifecycle == "destroy" then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.pos = owner.pos
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function find_gust_start_col(side: number, row_y: number, pulls: boolean): number?
    local opp_side = bit32.bxor(side, 1)
    local start_x = if side == 0 then 1 else 6
    local step_x = if side == 0 then 1 else -1
    -- ROM 0x080DB704..0x080DB718: find front-most opponent panel on `row_y`; abort row if it holds an obstacle.
    local front_x: number? = nil
    local x = start_x
    for _ = 1, 6 do
        local p = field.panel(x, row_y)
        if p and p.alliance == opp_side then
            front_x = x
            break
        end
        x += step_x
    end
    if not front_x or bit32.btest(field.flags(front_x, row_y), OBSTACLE_MASK) then
        return nil
    end
    if not pulls then
        return front_x
    end
    -- ROM 0x080DB72E..0x080DB746: Fan scans forward to the last panel before an obstacle or OOB.
    local cur = front_x
    while true do
        local nxt = cur + step_x
        if nxt < 1 or nxt > 6 or bit32.btest(field.flags(nxt, row_y), OBSTACLE_MASK) then
            return cur
        end
        cur = nxt
    end
end

type FanState = { pulls: boolean, wait: number, row: number }

local function fan_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    local lines = me.related1
    if lines and lines.active then
        lines.visible = false
        lines:set_lifecycle("destroy")
    end
    me.related1 = nil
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
        s.wait = 1
        s.row = 3
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = fan_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.knocked_back,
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
            if s.wait == 0 and me.related1 == nil then
                local lines = battle.spawn(WIND_LINES_KIND)
                if lines then
                    lines.panel_x, lines.panel_y = me.panel_x, me.panel_y
                    lines.alliance, lines.flip = me.alliance, me.flip
                    lines.related1 = me
                    me.related1 = lines
                end
            end
            if s.wait > 0 then
                return
            end
        end
        -- ROM 0x080DB66A..0x080DB674: decrements from 3 before firing -> emits `2 -> 1 -> 3`!
        s.row -= 1
        if s.row <= 0 then
            s.row = 3
        end
        local row_y = s.row
        local gx = find_gust_start_col(me.alliance, row_y, s.pulls)
        if gx then
            air_gust.spawn(gx, row_y, me.alliance, me.flip, s.pulls, false)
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
            s.wait = 1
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
