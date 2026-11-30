--!strict
-- EXE3 RockCube (0x08D, ROM Dimming 2 A6BE 0x080F8CB8 -> AtkObj 0x12 row 1 0x080D7A8E):
--   - Places a 200-HP neutral RockCube (`10-08` `rockcube-obj`, `shadow = "ground"`, `class = 0` up to 2/side)
--     on `(user.panel_x + facing, user.panel_y)` with SFX `0x93` (`fade`) and waits 60 ticks (`0x3C`) before undimming.
--   - Rises in `anim = 0` (13 steps, `0x080D7BC2`), stands in `anim = 2` with `collision.neutral_object` vs
--     `collision.everything` (`hit_mod = 3`) and `200` slide/push damage (`0x080D7B18: [r7+#1] = 0xC8`)!
--   - On 0 HP (`0x080D7C44`): spawns 2 `dust` (`14-0a`) debris + `14-02` anim 1 (16t) at `z + 16px` + SFX `0x95`
--     (`boulder-land`); on non-0 HP removal (`0x080D7C30`): spawns `14-09` anim 0 (4t) at `z + 12px`.

local collision = require("../rules/collision")
local common_debris = require("@exelib/rock/debris")
local dimming_chips = require("@exelib/dimming")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local CUBE_SPRITE = asset.sprite("rockcube-obj") -- A6BE 10-08
local DEBRIS_SPRITE = asset.sprite("dust") -- A6BE 14-0a
local VANISH_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 4 }
local DUST_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local PLACE_SOUND = asset.sound("fade") -- A6BE 0x93
local BREAK_SOUND = asset.sound("boulder-land") -- A6BE 0x95

local DEBRIS = common_debris.make_kind("rockcube/debris", DEBRIS_SPRITE, DUST_FX)

local LIFETIME = 6000
local RISE_STEPS = 13
local CUBE_HP = 200
local SLIDE_DAMAGE = 200
local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x0F880080
local SLIDE_OBSTACLE_BLOCK = 0x30800000 -- other obstacles block slide; actors (`0x0C000000`) get smashed (`0x080AFF24`)!
local CRUSHING_BITS = 0x0C800002
local WAIT = 60

type CubeState = {
    slide_dir: number,
    step_ticks: number,
    target_x: number,
}

local function can_cube_slide_to(nx: number, ny: number): boolean
    return field.valid(nx, ny) and field.check(nx, ny, SOLID_PANEL, SLIDE_OBSTACLE_BLOCK)
end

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
            common_debris.spawn(DEBRIS, battle.jitter(0xF, p), 0)
        end
        battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), DUST_FX)
        battle.play_sound(BREAK_SOUND)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local CUBE_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if me.sprite.steps < RISE_STEPS then
            return
        end
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.anim = 2
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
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
    obstacle.take_hits(me)
    local raw_hits = if me.has_collision then me.collision.hit_flags else 0
    local push_bits = bit32.band(raw_hits, 0x0300)
    local pushed_only = (push_bits == 0x0100 or push_bits == 0x0200) and not bit32.btest(raw_hits, CRUSHING_BITS)
    if pushed_only and prev_hp > 0 then
        -- ROM 0x080AFC48..0x080AFC8A (`ForgetsDamage`): pushing hits deal 0 damage and launch full-row slide!
        me.hp = prev_hp
        me.sprite.white = false
        if s.slide_dir == 0 and me.action == obstacle.action_byte(me, 8) then
            local dir = if push_bits == 0x0100 then 1 else -1
            local next_x = me.panel_x + dir
            if can_cube_slide_to(next_x, me.panel_y) then
                s.slide_dir = dir
                s.target_x = next_x
                s.step_ticks = 4
                me.future_panel_x = next_x
            end
        end
    end
    me:hit_spark()
    obstacle.tick_lifetime(me)
    local a = obstacle.react(me, "destroys")
    if a then
        local fn = CUBE_ACTIONS[a]
        if fn then
            fn(me)
        end
    end
    me:update_sprite()
    if me.has_collision then
        me.collision:present()
    end
end

local CUBE_KIND = new.kind {
    id = "rockcube/rock",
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
            me.element = 0
            me.hp, me.max_hp = CUBE_HP, CUBE_HP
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
}

local CONTROLLER = new.kind {
    id = "rockcube/controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "RockCube",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local user = me.related1
                local px = if user then user.panel_x else me.panel_x
                local py = if user then user.panel_y else me.panel_y
                local dir = if user then user.facing else (if me.alliance == 0 then 1 else -1)
                local tx = px + dir
                if field.valid(tx, py) then
                    local o = battle.spawn(CUBE_KIND, Vec3.new(py, me.alliance, 0))
                    if o then
                        o.panel_x, o.panel_y = tx, py
                        o.alliance = me.alliance
                        o:set_damage_word(SLIDE_DAMAGE)
                        o.run_while_dimmed = true
                        obstacle.register(o, me.alliance, 0)
                    end
                end
                battle.play_sound(PLACE_SOUND)
                me.timer = WAIT
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local rockcube: Chip = {
    codes = { "A", "C", "E", "H", "R", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 0,
    mb = 9,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        return dimming_chips.spawn(CONTROLLER, user, spec, true)
    end,
}

return { rockcube = rockcube }
