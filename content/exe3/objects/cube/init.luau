--!strict
-- EXE3 Cube obstacles (AtkObj 0x12, A6BE 0x080D7AA6, variant table 0x080D7A88):
--   - var 1 (rockcube, actor type 0x03): anim 2, 200 HP, 200 slide dmg, Null, SFX 0x95 (`boulder-land`).
--   - var 2 (metalcube, actor type 0x04): anim 3, 500 HP, 200 slide dmg, Null, SFX 0x95 (`boulder-land`).
--   - var 3 (icecube, actor type 0x05): anim 4, 200 HP, 200 slide dmg, Aqua (2), ice debris, SFX 0x125 (`icecube-break`).

local collision = require("../rules/collision")
local common_debris = require("@exelib/rock/debris")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local CUBE_SPRITE = asset.sprite("rockcube-obj") -- A6BE 10-08
local DEBRIS_SPRITE = asset.sprite("dust") -- A6BE 14-0a
local VANISH_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 4 }
local DUST_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local ROCK_BREAK_SOUND = asset.sound("boulder-land") -- A6BE 0x95
local ICE_BREAK_SOUND = asset.sound("icecube-break") -- A6BE 0x125

local DEBRIS = common_debris.make_kind("rockcube/debris", DEBRIS_SPRITE, DUST_FX)

local LIFETIME = 6000
local RISE_STEPS = 13
local SLIDE_DAMAGE = 200
local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x3F880080
local SLIDE_OBSTACLE_BLOCK = 0x00800000 -- neutral objects block slide; actors (`0x0C000000`) & own_objects (`0x30000000`) get smashed (`0x080AFF24`)!
local CRUSHING_BITS = 0x0C800002

type CubeSpec = {
    id: string,
    stand_anim: number,
    hp: number,
    element: number,
    debris_palette: number,
    break_sound: Sound,
}

type CubeState = {
    slide_dir: number,
    step_ticks: number,
    target_x: number,
}

local function can_cube_slide_to(nx: number, ny: number): boolean
    return field.valid(nx, ny) and field.check(nx, ny, SOLID_PANEL, SLIDE_OBSTACLE_BLOCK)
end

local function make_cube_kind(spec: CubeSpec): Kind
    local function cube_destroy(me: Object)
        local s = me.state :: CubeState
        s.slide_dir = 0
        if me.has_collision then
            me.collision:set_region(nil)
        end
        me:unreserve_panel(me.future_panel_x, me.future_panel_y)
        obstacle.release_tracking(me)
        obstacle.unregister(me)
        local p = me.pos
        if me.hp ~= 0 then
            battle.effect(Vec3.new(p.x, p.y, p.z + 0x0C_0000), VANISH_FX)
        else
            for _ = 1, 2 do
                common_debris.spawn(DEBRIS, battle.jitter(0xF, p), spec.debris_palette)
            end
            battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), DUST_FX)
            battle.play_sound(spec.break_sound)
        end
        me.visible = false
        me:set_lifecycle("destroy")
    end

    local actions: { [number]: (Object) -> () } = {
        [0] = function(me: Object)
            if me.sprite.steps < RISE_STEPS then
                return
            end
            if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
                me:set_action(2)
                return
            end
            me.anim = spec.stand_anim
            me.collision:set_region(regions.single)
            me.run_while_paused = false
            me:set_action(obstacle.action_byte(me, 8))
        end,
        [1] = function(me: Object)
            me.run_while_paused = false
            obstacle.return_to_idle(me)
        end,
        [2] = cube_destroy,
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
            if battle.dimmed() then
                return
            end
            local s = me.state :: CubeState
            if s.slide_dir == 0 then
                return
            end
            -- ROM 0x080AFED2..0x080AFFCA: full-row slide at `10 px/t` (`4` ticks/panel) across solid panels!
            local nx_pos = int.i32(me.pos.x + s.slide_dir * 0x0A_0000)
            me.pos = Vec3.new(nx_pos, me.pos.y, 0)
            local px, py = field.panel_at(nx_pos, me.pos.y, me.alliance)
            if field.valid(px, py) then
                me.panel_x, me.panel_y = px, py
                me.collision.panel_x, me.collision.panel_y = px, py
            end
            s.step_ticks -= 1
            if s.step_ticks <= 0 then
                me:unreserve_panel(me.future_panel_x, me.future_panel_y)
                me.panel_x = s.target_x
                me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
                me.collision.panel_x, me.collision.panel_y = me.panel_x, me.panel_y
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                if not field.solid(me.panel_x, me.panel_y) then
                    me.hp = 0
                    me:set_action(2)
                    return
                end
                local next_x = me.panel_x + s.slide_dir
                if can_cube_slide_to(next_x, me.panel_y) then
                    s.target_x = next_x
                    s.step_ticks = 4
                    me.future_panel_x = next_x
                    me:reserve_panel(next_x, me.panel_y)
                else
                    s.slide_dir = 0
                end
            end
        end,
    }

    local function tick_cube(me: Object)
        me.visible = true
        me.sprite.white = false
        local s = me.state :: CubeState
        local prev_hp = me.hp
        obstacle.take_hits(me, "ignored")
        local raw_hits = if me.has_collision then me.collision.hit_flags else 0
        local push_bits = bit32.band(raw_hits, 0x0C00)
        local pushed_only = (push_bits == 0x0400 or push_bits == 0x0800) and not bit32.btest(raw_hits, CRUSHING_BITS)
        if pushed_only and prev_hp > 0 then
            -- ROM 0x080AFC48..0x080AFC8A (`ForgetsDamage`): pushing hits deal 0 damage and launch full-row slide!
            me.hp = prev_hp
            me.sprite.white = false
            if s.slide_dir == 0 and me.action == obstacle.action_byte(me, 8) then
                local dir = if push_bits == 0x0400 then 1 else -1
                local next_x = me.panel_x + dir
                if can_cube_slide_to(next_x, me.panel_y) then
                    s.slide_dir = dir
                    s.target_x = next_x
                    s.step_ticks = 4
                    me.future_panel_x = next_x
                    me:reserve_panel(next_x, me.panel_y)
                end
            end
        end
        me:hit_spark()
        obstacle.tick_lifetime(me)
        local a = obstacle.react(me, "breaks")
        if a then
            local fn = actions[a]
            if fn then
                fn(me)
            end
        end
        -- ROM 0x080D7B8A -> 0x08000F84: steps sprite even while paused so stage-placed cubes finish rising before Custom opens.
        me:update_sprite_while_paused()
        if me.has_collision then
            me.collision:present()
        end
    end

    local kind: Kind
    kind = new.kind {
        id = spec.id,
        pool = "attack",
        state = { slide_dir = "i8", step_ticks = "u8", target_x = "u8" },
        update = function(me: Object)
            local l = me.lifecycle
            if l == "init" then
                if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                    obstacle.unregister(me)
                    me:free()
                    return
                end
                me.visible = true
                local sprite = me.sprite
                sprite:load(CUBE_SPRITE)
                sprite.shadow = "ground"
                me.anim, me.anim_loaded = 0, 0
                sprite:set_animation(0)
                sprite:step()
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
                me.element = spec.element
                me.hp, me.max_hp = spec.hp, spec.hp
                me:set_damage_word(SLIDE_DAMAGE)
                me.timer = LIFETIME
                if not me:create_collision() then
                    obstacle.unregister(me)
                    me:free()
                    return
                end
                me:setup_collision(collision.neutral_object, collision.everything, 3)
                me.collision:set_hit_effect(sparks.breaking)
                me.collision:set_region(nil)
                me.collision:present()
                me.lifecycle = "update"
                tick_cube(me)
            elseif l == "update" then
                tick_cube(me)
            else
                me:destroy()
            end
        end,
        -- ROM 0x08005B58 / 0x08005B74 / 0x08005B90: stage-placed cube on its panel's side.
        place = function(place_spec: PlaceSpec): Object?
            local x, y = place_spec.panel_x, place_spec.panel_y
            if not field.valid(x, y) then
                return nil
            end
            local panel = field.panel(x, y)
            local side = if panel then panel.alliance else place_spec.side
            local o = battle.spawn(kind, Vec3.new(y, side, 0))
            if not o then
                return nil
            end
            o.panel_x, o.panel_y = x, y
            o.alliance = side
            o:set_damage_word(SLIDE_DAMAGE)
            o.run_while_paused = true
            o.run_while_dimmed = true
            obstacle.register(o, side, 0)
            return o
        end,
    }
    return kind
end

return {
    rock_kind = make_cube_kind {
        id = "rockcube/rock",
        stand_anim = 2,
        hp = 200,
        element = 0,
        debris_palette = 0,
        break_sound = ROCK_BREAK_SOUND,
    },
    metal_kind = make_cube_kind {
        id = "rockcube/metal",
        stand_anim = 3,
        hp = 500,
        element = 0,
        debris_palette = 0,
        break_sound = ROCK_BREAK_SOUND,
    },
    ice_kind = make_cube_kind {
        id = "rockcube/ice",
        stand_anim = 4,
        hp = 200,
        element = 2,
        debris_palette = 1,
        break_sound = ICE_BREAK_SOUND,
    },
    SLIDE_DAMAGE = SLIDE_DAMAGE,
}
