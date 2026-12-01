--!strict
-- EXE3 periodic stage PlasmaSpark hazard (EffObj 0x0A, A6BE 0x080EE8B0, stage actor type 0x08 at 0x08005BEA):
--   - Heavy NetBattle stages place two instances: one targeting side 0 panels (`side = 0`), one targeting
--     side 1 panels (`side = 1`).
--   - Every 12 frames (while fighting and not dimmed/over), advances `row_cycle = (row_cycle + 1) % 4`
--     (initialized to 1), scans rows y = 1..3 from that side's back column inward (`x = 1..6` for side 0,
--     `x = 6..1` for side 1) for the first panel belonging to `side` without `0x0800_0000` (obstacle bit):
--     if `y == row_cycle` it picks `(x, y)` immediately; otherwise collects candidates and picks one via RNG2.
--   - Spawns `AttackObj_PlasmaSpark` (`10-07` anim 1, 15t, 50 Elec damage, `hit_mod = 1`, `alliance = side ^ 1`).

local collision = require("../rules/collision")
local regions = require("@exelib/regions")

local PLASMA_SPARK_SPRITE = asset.sprite("plasma-spark") -- A6BE 10-07
local SPARK_DAMAGE = 50
local INTERVAL = 12

-- ROM 0x080EE99C: side 0 (`req=0, forbid=0x0800_0020`), side 1 (`req=0x20, forbid=0x0800_0000`).
local SIDE_REQ: { [number]: number } = { [0] = 0x0000_0000, [1] = 0x0000_0020 }
local SIDE_FORBID: { [number]: number } = { [0] = 0x0800_0020, [1] = 0x0800_0000 }

type SparkState = { life: number }

local STAGE_SPARK_KIND = new.kind {
    id = "stage/plasma-spark",
    pool = "attack",
    state = { life = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(PLASMA_SPARK_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            local p = me.pos
            me.pos = Vec3.new(p.x, p.y, 0)
            ;(me.state :: SparkState).life = 14
            if field.valid(me.panel_x, me.panel_y) and me:create_collision() then
                me:setup_collision(collision.attack, collision.hits_navis, 1)
                me.collision:set_region(regions.single)
                me.collision:present()
                field.highlight(me.panel_x, me.panel_y)
            end
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if me.has_collision then
                local c = me.collision
                c:remove()
                if c.hit_flags ~= 0 then
                    c:set_region(nil)
                end
            end
            if battle.over() then
                if me.has_collision then
                    me.collision:set_region(nil)
                end
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: SparkState
            if s.life <= 0 then
                if me.has_collision then
                    me.collision:set_region(nil)
                end
                me:set_lifecycle("destroy")
                return
            end
            s.life -= 1
            if me.has_collision then
                if me.collision.region ~= nil then
                    field.highlight(me.panel_x, me.panel_y)
                end
                me.collision:present()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function pick_target_panel(side: number, row_cycle: number): (number?, number?)
    local req = SIDE_REQ[side]
    local forbid = SIDE_FORBID[side]
    local start_x = if side == 0 then 1 else 6
    local step_x = if side == 0 then 1 else -1
    local cand_x: { number } = {}
    local cand_y: { number } = {}
    for y = 1, 3 do
        local x = start_x
        while field.valid(x, y) do
            if field.check(x, y, req, forbid) then
                if y == row_cycle then
                    return x, y
                end
                table.insert(cand_x, x)
                table.insert(cand_y, y)
                break
            end
            x += step_x
        end
    end
    local n = #cand_x
    if n == 0 then
        return nil, nil
    end
    local idx = (battle.rng_positive() % n) + 1
    return cand_x[idx], cand_y[idx]
end

type StageState = {
    row_cycle: number,
}

local plasma_stage = {}

plasma_stage.kind = new.kind {
    id = "stage/plasma",
    pool = "effect",
    state = { row_cycle = "u8" },
    update = function(me: Object)
        if not battle.fighting() or battle.paused() or battle.dimmed() or battle.over() then
            return
        end
        local t = me.timer - 1
        me.timer = int.u16(t)
        if t > 0 then
            return
        end
        me.timer = INTERVAL
        local s = me.state :: StageState
        local next_row = s.row_cycle + 1
        if next_row > 3 then
            next_row = 0
        end
        s.row_cycle = next_row
        local tx, ty = pick_target_panel(me.alliance, next_row)
        if tx ~= nil and ty ~= nil then
            local spark = battle.spawn(STAGE_SPARK_KIND)
            if spark then
                spark.panel_x, spark.panel_y = tx, ty
                spark.alliance = bit32.bxor(me.alliance, 1)
                spark.flip = 0
                spark.element = 3 -- Elec
                spark:set_damage_word(SPARK_DAMAGE)
            end
        end
    end,
    place = function(spec: PlaceSpec): Object?
        local o = battle.spawn(plasma_stage.kind)
        if not o then
            return nil
        end
        o.alliance = spec.side
        o.timer = INTERVAL
        ;(o.state :: StageState).row_cycle = 1
        return o
    end,
}

return plasma_stage
