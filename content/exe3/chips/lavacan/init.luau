--!strict

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local element = require("@exelib/element")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")
local panels = require("@exelib/panels")
local U = {
    air_gust = require("../objects/air_gust"),
    rising_bubble = require("../objects/rising_bubble"),
    team_shot_puff_fx = new.effect { sprite = asset.sprite("immobilized"), anim = 2, palette = 0, steps = 4 },
    fireratn_die_fx = new.effect { sprite = asset.sprite("immobilized"), anim = 4, palette = 0, steps = 4 },
    hit_sound = asset.sound("hit"), -- A6BE 0x6F
    cannon_sound = asset.sound("cannon"), -- A6BE 0x74
    damage_bonus_sound = asset.sound("damage-bonus"), -- A6BE 0xED
    team_shot_sprite = asset.sprite("team-shot"),
    rockarm_immobilize = { statuses.immobilize_30, statuses.immobilize_60, statuses.immobilize } :: { Status },
}
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local THROW_SOUND = asset.sound("minibomb-throw")
local LAVACAN_CHARGE_SOUND = asset.sound("lavacan-charge") -- A6BE 0x115
local LAVACAN_BOOST_SOUND = asset.sound("lavacan-boost") -- A6BE 0x116
local ICEBALL_LAND_SOUND = asset.sound("iceball-land") -- A6BE 0x124
local LAVABALL_LAND_SOUND = asset.sound("lavaball-land") -- A6BE 0x114
local LAVACAN_SPRITE = asset.sprite("lavacan")
local CANNBALL_SPRITE = asset.sprite("cannball")
type ActTimer = { timer: number }

-- =============================================================================
-- 6. LavaCan1-3 (0x007..0x009), Volcano (0x072), IceBall (0x019), LavaBall (0x01A)
--    - LavaCan1-3 & Volcano (Fam 0x34 `0x080B3FAC` -> Atk 0x01 `0x080D5E28`, `lockout = 10`):
--      30t windup (`0x36` + `0c-33` anim 0, SFX `0x115`) -> `0x3D` (`14t`) + `0c-33` anim 1;
--      reverts own-side `"lava"` panels to `"normal"` (+10 dmg each); on hit bursts `0c-15` (`SFX 0xA9`)
--      across `regions.fork` (`absorbed == 0`) or `regions.wide` + `piercing` (`absorbed > 0`)!
--    - IceBall / LavaBall (Fam 0x07 sub 5/6 -> Atk #5 `10-2d` pal 1/2): ballistic throw
--      to `(x+3*dir, y)`; IceBall sets `"ice"` (NO direct freeze status!, SFX `0x124`),
--      LavaBall sets `"lava"` (SFX `0x114`)!
-- =============================================================================
local LAVACAN_LOOKS = {
    attachment.look { sprite = LAVACAN_SPRITE, palette = 0 },
    attachment.look { sprite = LAVACAN_SPRITE, palette = 1 },
    attachment.look { sprite = LAVACAN_SPRITE, palette = 2 },
    attachment.look { sprite = LAVACAN_SPRITE, palette = 3 },
}

type LavaShotState = { boosted: boolean }

local LAVACAN_SHOT_KIND = new.kind {
    id = "lavacan/lavacan-shot",
    pool = "attack",
    state = { boosted = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: LavaShotState
            me.visible = false
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            me.element = 1 -- fire
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM 0x080D5CE4 rows 0x0D/0x0E: both use plain `collision.attack` (`0x01`, blocked by Invis);
            -- boosted (`r4=0x8E`) uses `sparks.blast` and passes through targets down the row.
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(if s.boosted then sparks.blast else sparks.fire)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: LavaShotState
            if c.hit_flags ~= 0 and not s.boosted then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local nx = me.panel_x + me.facing
            if not field.valid(nx, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            me.panel_x = nx
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:set_region(regions.single)
            c:present()
        else
            me:destroy()
        end
    end,
}

type LavaCanActState = { timer: number, absorbed: number }

local function make_lavacan_action(id: string, pal_idx: number, three_rows: boolean): Action
    return new.action {
        id = id,
        state = { timer = "u16", absorbed = "u8" },
        update = function(me: Object, s: LavaCanActState)
            if me.step_init == 0 then
                me:set_animation(anims.FLAMETHROWER)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, LAVACAN_LOOKS[pal_idx] or LAVACAN_LOOKS[1], "related", 0)
                s.timer = 0
                s.absorbed = 0
                -- ROM 0x0800BF5A: count & consume all `"lava"` panels on user's own side!
                for py = 1, 3 do
                    for px = 1, 6 do
                        local p = field.panel(px, py)
                        if p and p.alliance == me.alliance and p.kind == "lava" then
                            s.absorbed += 1
                            field.set_type(px, py, "normal")
                        end
                    end
                end
                battle.play_sound(if s.absorbed > 0 then LAVACAN_BOOST_SOUND else LAVACAN_CHARGE_SOUND)
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 30 then
                -- ROM 0x080B404E: switch MegaMan to `0x3D` (`LAVACAN_FIRE`, 14t) and attachment `0c-33` to `anim 1`!
                me:set_animation(anims.LAVACAN_FIRE)
                if me.related1 then
                    me.related1.anim, me.related1.anim_loaded = 1, 0xFF
                end
            elseif s.timer == 32 then
                local base_dmg = me.attack_damage + me.extra + s.absorbed * 10
                local dmg_word = int.u32(base_dmg + me.hit_param * 0x10000)
                local boosted = s.absorbed > 0
                battle.play_sound(if boosted then U.damage_bonus_sound else U.cannon_sound)
                local sx = me.panel_x + me.facing
                local rows = if three_rows then { me.panel_y, me.panel_y - 1, me.panel_y + 1 } else { me.panel_y }
                for _, ry in rows do
                    if field.valid(sx, ry) then
                        local shot = battle.spawn(LAVACAN_SHOT_KIND)
                        if shot then
                            shot.panel_x, shot.panel_y = sx, ry
                            shot.alliance, shot.flip = me.alliance, me.flip
                            shot.element = 1 -- fire
                            shot:set_damage_word(dmg_word)
                            ;(shot.state :: LavaShotState).boosted = boosted
                        end
                    end
                end
            elseif s.timer >= 44 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

local VOLCANO_ACTION = make_lavacan_action("volcano/action", 4, true)

type ElemBallState = {
    land_px: number,
    land_py: number,
    ticks_left: number,
    vz: number,
    is_ice: boolean,
}

local ELEM_BALL_SPEED_X = 0x02_C000
local ELEM_BALL_INIT_VZ = 0x02_72EF
local ELEM_BALL_GRAVITY = -0x2800
local ELEM_BALL_FLIGHT_TICKS = 45

local ELEM_BALL_KIND = new.kind {
    id = "lavacan/elem-ball",
    pool = "attack",
    state = {
        land_px = "i8",
        land_py = "i8",
        ticks_left = "u8",
        vz = "i32",
        is_ice = "bool",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: ElemBallState
            me.visible = true
            local sprite = me.sprite
            sprite:load(CANNBALL_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = if s.is_ice then 1 else 2
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks_left = ELEM_BALL_FLIGHT_TICKS
            s.vz = ELEM_BALL_INIT_VZ
            me.vel = Vec3.new(me.facing * ELEM_BALL_SPEED_X, 0, ELEM_BALL_INIT_VZ)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() or battle.dimmed() then
                if battle.over() then
                    me.visible = false
                    me:set_lifecycle("destroy")
                end
                return
            end
            local s = me.state :: ElemBallState
            s.ticks_left -= 1
            if s.ticks_left > 0 then
                local vz = int.i32(s.vz + ELEM_BALL_GRAVITY)
                s.vz = vz
                local p = me.pos
                local nz = int.i32(p.z + vz)
                if nz > 0 then
                    me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, nz)
                    me:update_sprite()
                    return
                end
            end
            local lx, ly = s.land_px, s.land_py
            local end_x = (40 * lx - 140) * 0x10000
            local end_y = (24 * ly - 20) * 0x10000
            me.pos = Vec3.new(end_x, end_y, 0)
            if field.valid(lx, ly) then
                -- ROM 0x080D6500..0x080D658E: arm hitbox unconditionally on valid panels before solidity check!
                battle.hitbox(me, {
                    panel_x = lx,
                    panel_y = ly,
                    element = if s.is_ice then 2 else 1,
                    z = 0,
                    region = regions.single,
                    hit_effect = if s.is_ice then sparks.aqua else sparks.fire,
                    target = collision.hits_navis,
                    self_type = collision.thrown_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                if field.solid(lx, ly) then
                    field.set_type(lx, ly, if s.is_ice then "ice" else "lava")
                    battle.play_sound(if s.is_ice then ICEBALL_LAND_SOUND else LAVABALL_LAND_SOUND)
                end
            end
            battle.effect(Vec3.new(end_x, end_y, 0), PUFF_FX)
            me.visible = false
            me:set_lifecycle("destroy")
        else
            me:destroy()
        end
    end,
}

local function make_elem_ball_action(id: string, is_ice: boolean): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.BOMB_THROW)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 7 then
                battle.play_sound(THROW_SOUND)
                local p = me.pos
                local origin = Vec3.new(int.i32(p.x - me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
                local b = battle.spawn(ELEM_BALL_KIND, origin)
                if b then
                    b.panel_x, b.panel_y = me.panel_x, me.panel_y
                    b.alliance, b.flip = me.alliance, me.flip
                    b.element = if is_ice then 2 else 1
                    b:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    local bs = b.state :: ElemBallState
                    bs.land_px = me.panel_x + me.facing * 3
                    bs.land_py = me.panel_y
                    bs.is_ice = is_ice
                end
            elseif s.timer >= 22 then
                me:exit_attack()
            end
        end,
    }
end

local chips: { [string]: Chip } = {
    lavacan1 = {
        action = make_lavacan_action("lavacan1/action", 1, false),
        codes = { "A", "G", "S", "T", "V" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 0,
        mb = 34,
        damage = 90,
        hit_param = 0,
        lockout = 10,
        flags = { "has_damage", "standard_library", "library" },
    },
    lavacan2 = {
        action = make_lavacan_action("lavacan2/action", 2, false),
        codes = { "B", "D", "F", "M", "O" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 1,
        mb = 42,
        damage = 120,
        hit_param = 0,
        lockout = 10,
        flags = { "has_damage", "standard_library", "library" },
    },
    lavacan3 = {
        action = make_lavacan_action("lavacan3/action", 3, false),
        codes = { "E", "H", "J", "R", "W" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 2,
        mb = 60,
        damage = 150,
        hit_param = 0,
        lockout = 10,
        flags = { "has_damage", "standard_library", "library" },
    },
    volcano = {
        action = VOLCANO_ACTION,
        codes = { "A", "G", "J", "Y", "Z" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 3,
        mb = 75,
        damage = 150,
        hit_param = 0,
        lockout = 10,
        flags = { "has_damage", "standard_library", "library" },
    },
    iceball = {
        action = make_elem_ball_action("iceball/action", true),
        codes = { "F", "I", "M", "Q", "S", "*" },
        element = "aqua",
        family = "aqua",
        class = "standard",
        rarity = 2,
        mb = 18,
        damage = 120,
        hit_param = 0,
        lockout = 60,
        flags = { "has_damage", "standard_library", "library" },
    },
    lavaball = {
        action = make_elem_ball_action("lavaball/action", false),
        codes = { "B", "C", "H", "N", "W", "*" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 2,
        mb = 20,
        damage = 140,
        hit_param = 0,
        lockout = 60,
        flags = { "has_damage", "standard_library", "library" },
    },
}

return chips
