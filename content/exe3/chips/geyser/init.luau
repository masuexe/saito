--!strict

local anims = require("../lib/anims")
local collision = require("../rules/collision")
local element = require("@exelib/element")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local BUBBLE_SPLASH_FX = new.effect { sprite = asset.sprite("bubble-splash"), anim = 0, palette = 0, steps = 26 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local THROW_SOUND = asset.sound("minibomb-throw")
local FREEZE_SOUND = asset.sound("freeze")
local GEYSER_ERUPT_SOUND = asset.sound("checkmate") -- A6BE 0xB2
local YOYO_SPRITE = asset.sprite("yoyo")
local GEYSER_SPRITE = asset.sprite("geyser-obj")
type ActTimer = { timer: number }

-- 11a. Geyser (0x06B, A6BE `0x080B3462` -> Atk 0x2D `0x080DB78E`, `lockout = 60`):
--      Throws `0c-21` (`with_sprite`) 40t parabolic arc to `(x+3*dir, y)`.
--      **ONLY erupts if landing panel is a HOLE (non-solid!)**; fizzles in `14-02` puff on solid panel!
--      Eruption (`10-23`): `anim 0` (20t, SFX `0xB2`, center hole hit) -> `regions.neighbors` (`0x0A`)
--      Aqua splash + `anim 1` (15t) -> `regions.diagonals` (`0x0C`) Aqua splash + SFX `0xAE` + `anim 2` (20t)!
type GeyserState = {
    land_px: number,
    land_py: number,
    stage: number, -- 0=flight, 1=anim0(20t), 2=anim1(15t), 3=anim2(20t)
    tick: number,
    vz: number,
}

local GEYSER_SPEED_X = 0x02_E666
local GEYSER_INIT_VZ = 0x02_3E0D
local GEYSER_GRAVITY = -0x2800

local GEYSER_KIND = new.kind {
    id = "geyser/geyser",
    pool = "attack",
    state = { land_px = "i8", land_py = "i8", stage = "u8", tick = "u8", vz = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: GeyserState
            me.visible = true
            local sprite = me.sprite
            sprite:load(YOYO_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            s.stage = 0
            s.tick = 43
            s.vz = GEYSER_INIT_VZ
            me.vel = Vec3.new(me.facing * GEYSER_SPEED_X, 0, GEYSER_INIT_VZ)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.plain)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: GeyserState
            if s.stage == 0 then
                local vz = int.i32(s.vz + GEYSER_GRAVITY)
                s.vz = vz
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, math.max(0, int.i32(p.z + vz)))
                s.tick -= 1
                if s.tick <= 0 then
                    local lx, ly = s.land_px, s.land_py
                    if not field.valid(lx, ly) or field.solid(lx, ly) then
                        if field.valid(lx, ly) then
                            local ex, ey = field.center(lx, ly)
                            battle.effect(Vec3.new(ex, ey, 0), PUFF_FX)
                        else
                            battle.effect(Vec3.new(me.pos.x, me.pos.y, 0), PUFF_FX)
                        end
                        c:set_region(nil)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    local ex, ey = field.center(lx, ly)
                    me.panel_x, me.panel_y = lx, ly
                    c.panel_x, c.panel_y = lx, ly
                    me.pos = Vec3.new(ex, ey, 0)
                    local sprite = me.sprite
                    sprite:load(GEYSER_SPRITE)
                    sprite.shadow = "with_sprite"
                    me.anim, me.anim_loaded = 0, 0xFF
                    c:set_region(regions.single)
                    battle.play_sound(GEYSER_ERUPT_SOUND)
                    s.stage = 1
                    s.tick = 20
                end
            elseif s.stage == 1 then
                s.tick -= 1
                if s.tick <= 0 then
                    -- ROM 0x080DB958: orthogonal cross (`regions.neighbors` = `0x0A`) Aqua burst + `anim 1` (15t)!
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 2, -- aqua
                        z = 0,
                        region = regions.neighbors,
                        hit_effect = sparks.aqua,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.region_effects(me.panel_x, me.panel_y, regions.neighbors, me.alliance, BUBBLE_SPLASH_FX, 0)
                    me.anim, me.anim_loaded = 1, 0xFF
                    s.stage = 2
                    s.tick = 15
                end
            elseif s.stage == 2 then
                s.tick -= 1
                if s.tick <= 0 then
                    -- ROM 0x080DB98C: diagonal X (`regions.diagonals` = `0x0C`) Aqua burst + SFX `0xAE` + `anim 2` (20t)!
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 2, -- aqua
                        z = 0,
                        region = regions.diagonals,
                        hit_effect = sparks.aqua,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.region_effects(me.panel_x, me.panel_y, regions.diagonals, me.alliance, BUBBLE_SPLASH_FX, 0)
                    battle.play_sound(FREEZE_SOUND)
                    me.anim, me.anim_loaded = 2, 0xFF
                    s.stage = 3
                    s.tick = 20
                end
            else
                s.tick -= 1
                if s.tick <= 0 then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local GEYSER_ACTION = new.action {
    id = "geyser/action",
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
            local g = battle.spawn(GEYSER_KIND, origin)
            if g then
                g.panel_x, g.panel_y = me.panel_x, me.panel_y
                g.alliance, g.flip = me.alliance, me.flip
                g.element = 2
                g:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                local gs = g.state :: GeyserState
                gs.land_px = me.panel_x + me.facing * 3
                gs.land_py = me.panel_y
            end
        elseif s.timer >= 22 then
            me:exit_attack()
        end
    end,
}

local chips: { [string]: Chip } = {
    geyser = {
        action = GEYSER_ACTION,
        codes = { "B", "C", "L", "S", "W" },
        element = "aqua",
        family = "aqua",
        class = "standard",
        rarity = 3,
        mb = 22,
        damage = 200,
        hit_param = 0,
        lockout = 60,
        flags = { "has_damage", "standard_library", "library" },
    },
}

return chips
