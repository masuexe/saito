--!strict

local anims = require("../lib/anims")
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
local INST_EXPLOSION_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 }
local BLAST_SOUND = asset.sound("hit-bomb")
local SNAKE_SOUND = asset.sound("snake") -- A6BE 0xD2
local CRACK_SHOT_SOUND = asset.sound("crack-shot") -- A6BE 0x7E
local SHOCKWAVE_SOUND = asset.sound("shockwave") -- A6BE 0x7A
local ROCKARM_SPRITE = asset.sprite("rockarm-obj")
local SHOCKWAVE_SPRITE = asset.sprite("shockwave")
local BREAK_ELEM = element.byte("null", { "break" })
type ActTimer = { timer: number }
local ROCKARM_IMMOBILIZE: { Status } = { statuses.immobilize_30, statuses.immobilize_60, statuses.immobilize }

-- 11f. RockArm1-3 (0x091..0x093): A6BE Fam 0x1C (`0x080B2B60`, `lockout = 32`) -> Atk 0x22 (`0x080D9980`):
--      Drops RockArm (`04-21` pal 0/1/2, `shadow = "ground"`, `anim 1` from z=180 at 8 px/t, SFX `0xD2`, class 1)
--      onto `(x+dir, y)`; on landing switches to `anim 2` slam (step 4 `[0x01]`), breaks landing panel, shakes
--      camera `(2, 30)` + `immobilize_60` on solid panels (`SFX 0x7E`), and launches `10-00` ShockWave (`10/10/8t`
--      per panel, `SFX 0x7A`); stays 60t as breakable obstacle (`14-00` + `0x76` if broken, `14-09` if expired)!
type RockWaveState = { pal: number, tick: number, spawned_next: boolean }

local ROCKARM_WAVE_KIND: Kind
ROCKARM_WAVE_KIND = new.kind {
    id = "rockarm/rockarm-wave",
    pool = "attack",
    state = { pal = "u8", tick = "u8", spawned_next = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: RockWaveState
            me.visible = true
            local sprite = me.sprite
            sprite:load(SHOCKWAVE_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            local anim_idx = math.clamp(s.pal, 0, 2)
            me.anim, me.anim_loaded = anim_idx, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.element = 0 -- ROM 0x080D68A0: Null element (0), NOT Break!
            s.tick = 0
            s.spawned_next = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.shock)
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            battle.play_sound(SHOCKWAVE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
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
            local s = me.state :: RockWaveState
            s.tick += 1
            local step_t = ({ 23, 15, 10 })[s.pal + 1] or 23
            if not s.spawned_next and s.tick >= step_t then
                s.spawned_next = true
                local nx = me.panel_x + me.facing
                if field.valid(nx, me.panel_y) and field.solid(nx, me.panel_y) then
                    local w = battle.spawn(ROCKARM_WAVE_KIND)
                    if w then
                        w.panel_x, w.panel_y = nx, me.panel_y
                        w.alliance, w.flip = me.alliance, me.flip
                        w.element = 0
                        w:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        ;(w.state :: RockWaveState).pal = s.pal
                    end
                end
            end
            local life_t = ({ 28, 21, 14 })[s.pal + 1] or 28
            if s.tick >= life_t then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if c.region ~= nil then
                field.highlight(me.panel_x, me.panel_y)
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type RockArmObjState = { pal: number, stage: number, tick: number }

local ROCKARM_OBJ_KIND = new.kind {
    id = "rockarm/rockarm-object",
    pool = "attack",
    state = { pal = "u8", stage = "u8", tick = "u8" },
    update = function(me: Object)
        local function shatter(c: Collision)
            c:set_region(nil)
            me:unreserve_panel(me.future_panel_x, me.future_panel_y)
            obstacle.release_tracking(me)
            obstacle.unregister(me)
            battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x0C_0000), INST_EXPLOSION_FX)
            battle.play_sound(BLAST_SOUND)
            me.visible = false
            me:set_lifecycle("destroy")
        end
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: RockArmObjState
            me.visible = true
            local sprite = me.sprite
            sprite:load(ROCKARM_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = s.pal
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 1, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0xB4_0000) -- z = 180
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 0xFFFF, 0xFFFF
            s.stage = 0
            s.tick = 20
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.poison_mask, collision.hit_by_other_side, 3)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me:unreserve_panel(me.future_panel_x, me.future_panel_y)
                obstacle.release_tracking(me)
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: RockArmObjState
            if me.hp == 0 or (s.stage >= 2 and not field.solid(me.panel_x, me.panel_y)) or (s.stage == 3 and bit32.btest(c.hit_flags, 0x3E000002)) then
                shatter(c)
                return
            end
            if s.stage == 3 and c.final_damage > 0 then
                me.sprite.white = true
                battle.play_sound(U.hit_sound)
            end
            me.hp = 0xFFFF
            if battle.dimmed() then
                c:present()
                return
            end
            if s.stage == 0 then
                -- ROM 0x080D99F2 / 0x080D9AB8: 20t hover at `z = 180` before falling!
                s.tick -= 1
                if s.tick <= 0 then
                    s.stage = 1
                end
            elseif s.stage == 1 then
                local p = me.pos
                local nz = int.i32(p.z - 0x08_0000)
                if nz <= 0 then
                    me.pos = Vec3.new(p.x, p.y, 0)
                    c:set_region(regions.single)
                    s.stage = 2
                else
                    me.pos = Vec3.new(p.x, p.y, nz)
                end
            elseif s.stage == 2 then
                -- Body collision just resolved slam on tick T+1 (`0x080D9AE4..0x080D9B7E`).
                local lp = field.panel(me.panel_x, me.panel_y)
                local is_sand = lp ~= nil and lp.kind == "sand"
                if not is_sand then
                    battle.hitbox(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0,
                        region = regions.field,
                        hit_effect = nil,
                        target = collision.hits_navis,
                        self_type = collision.thrown,
                        damage = 0,
                        stamina = 0,
                        hit_mod = 0,
                        status = ROCKARM_IMMOBILIZE[s.pal + 1] or statuses.immobilize_60,
                    })
                    battle.shake_camera(2, 30)
                    battle.play_sound(CRACK_SHOT_SOUND)
                    local wx = me.panel_x + me.facing
                    if field.valid(wx, me.panel_y) and field.solid(wx, me.panel_y) then
                        local w = battle.spawn(ROCKARM_WAVE_KIND)
                        if w then
                            w.panel_x, w.panel_y = wx, me.panel_y
                            w.alliance, w.flip = me.alliance, me.flip
                            w.element = 0
                            w:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            ;(w.state :: RockWaveState).pal = s.pal
                        end
                    end
                end
                if not field.check(me.panel_x, me.panel_y, panels.SOLID, 0x3E080080) then
                    shatter(c)
                    return
                end
                me.anim, me.anim_loaded = 2, 0xFF
                s.stage = 3
                s.tick = 60
            else
                if bit32.btest(c.hit_flags, 0x3E00_0000) then
                    c:set_region(nil)
                end
                s.tick -= 1
                if s.tick <= 0 then
                    shatter(c)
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

local function make_rockarm_action(id: string, pal: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.FLAMETHROWER)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 1 then
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local o = battle.spawn(ROCKARM_OBJ_KIND)
                    if o then
                        o.panel_x, o.panel_y = sx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = BREAK_ELEM
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(o.state :: RockArmObjState).pal = pal
                        obstacle.register(o, me.alliance, 1)
                        battle.play_sound(SNAKE_SOUND)
                    end
                end
            elseif s.timer >= 15 then
                me:exit_attack()
            end
        end,
    }
end

local chips: { [string]: Chip } = {
    rockarm1 = {
        action = make_rockarm_action("rockarm1/action", 0),
        codes = { "D", "H", "J", "O", "P", "*" },
        element = "null",
        family = "break",
        class = "standard",
        rarity = 0,
        mb = 23,
        damage = 100,
        hit_param = 0,
        lockout = 32,
        flags = { "has_damage", "standard_library", "library" },
    },
    rockarm2 = {
        action = make_rockarm_action("rockarm2/action", 1),
        codes = { "G", "M", "P", "S", "V", "*" },
        element = "null",
        family = "break",
        class = "standard",
        rarity = 1,
        mb = 35,
        damage = 150,
        hit_param = 0,
        lockout = 32,
        flags = { "has_damage", "standard_library", "library" },
    },
    rockarm3 = {
        action = make_rockarm_action("rockarm3/action", 2),
        codes = { "C", "I", "L", "T", "Z" },
        element = "null",
        family = "break",
        class = "standard",
        rarity = 2,
        mb = 47,
        damage = 200,
        hit_param = 0,
        lockout = 32,
        flags = { "has_damage", "standard_library", "library" },
    },
}

return chips
