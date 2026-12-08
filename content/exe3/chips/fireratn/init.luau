--!strict

local anims = require("../lib/anims")
local collision = require("../rules/collision")
local element = require("@exelib/element")
local regions = require("@exelib/regions")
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
local ZAPRING_SOUND = asset.sound("zapring") -- A6BE 0xB0
local RATTON_SPRITE = asset.sprite("ratton")
type ActTimer = { timer: number }
local FIRERATN_DIE_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 4, palette = 0, steps = 4 }

-- 11e. FireRatn (0x075): A6BE Fam 0x1D sub 4 (`0x080B2BE4`) -> Atk 0x24 (`0x080D9F40`, `lockout = 10`):
--      Places 200-HP stationary Ratton obstacle (`0c-20` pal 0, `shadow = "with_sprite"`, class 1) on panel ahead;
--      sits idle until **ignited by Fire damage OR standing on a Lava panel**, then charges at 10 px/t (`4t/X, 2t/Y`),
--      turning 90 degrees once toward enemy, exploding (`14-00` + SFX `0x76`) for 230 Null dmg!
type FireRatnState = { ignited: boolean, turned: boolean, dir_x: number, dir_y: number, step_ticks: number }

local FIRERATN_OBJ_KIND = new.kind {
    id = "fireratn/fireratn-obstacle",
    pool = "attack",
    state = { ignited = "bool", turned = "bool", dir_x = "i8", dir_y = "i8", step_ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(RATTON_SPRITE)
            -- ROM 0x080D9F86 & 0x080D9F38: `0c-20` uses `with_sprite` and `palette = 0`, `set_flip(me.alliance)`.
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0 -- Null (Chip 0x075 is Null element, Fire family!)
            me.hp, me.max_hp = 200, 200
            local s = me.state :: FireRatnState
            s.ignited = false
            s.turned = false
            s.dir_x = me.facing
            s.dir_y = 0
            s.step_ticks = 1
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision:set_region(regions.single)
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
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            if me.hp == 0 or not field.solid(me.panel_x, me.panel_y) then
                if me.hp == 0 then
                    battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x04_0000), INST_EXPLOSION_FX)
                    battle.play_sound(BLAST_SOUND)
                else
                    battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x04_0000), FIRERATN_DIE_FX)
                end
                c:set_region(nil)
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            -- ROM 0x080DA1D4: keeps destructible obstacle collision (`row 0x3E/0x3F`, 200 HP, instant-break `0x3E000002`) in BOTH idle & charge!
            local fire_dmg = c:element_damage(1)
            local killed_by_hit = bit32.btest(c.hit_flags, 0x3E000002)
            local taken = c.final_damage
            if killed_by_hit then
                me.hp = 0
            elseif taken > 0 then
                me:subtract_hp(taken)
                if me.hp > 0 then
                    me.sprite.white = true
                    battle.play_sound(U.hit_sound)
                end
            end
            if me.hp == 0 then
                battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x04_0000), INST_EXPLOSION_FX)
                battle.play_sound(BLAST_SOUND)
                c:set_region(nil)
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: FireRatnState
            if not s.ignited then
                local cur_p = field.panel(me.panel_x, me.panel_y)
                if fire_dmg > 0 or (cur_p ~= nil and cur_p.kind == "lava") then
                    s.ignited = true
                    s.step_ticks = 1
                    me.anim, me.anim_loaded = 1, 0xFF
                end
                c:present()
            else
                -- Ignited FireRatn (`0x080DA07C`): 10 px/t (`4t` per X panel, `2t` per Y panel), highlights panel, stays destructible!
                field.highlight(me.panel_x, me.panel_y)
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + s.dir_x * 0x0A_0000), int.i32(p.y + s.dir_y * 0x0A_0000), 0)
                local nx, ny = field.panel_at(me.pos.x, me.pos.y, me.alliance)
                me.panel_x, me.panel_y = nx, ny
                if not field.valid(nx, ny) or not field.solid(nx, ny) then
                    battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x04_0000), FIRERATN_DIE_FX)
                    c:set_region(nil)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                s.step_ticks -= 1
                if s.step_ticks <= 0 then
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                    if not s.turned then
                        local opp_side = bit32.bxor(me.alliance, 1)
                        for _, opp in battle.alive_actors(opp_side) do
                            if not opp:status("dead") and opp.panel_y ~= me.panel_y and (opp.panel_x - me.panel_x) * me.facing <= 0 then
                                s.turned = true
                                s.dir_x = 0
                                s.dir_y = if opp.panel_y > me.panel_y then 1 else -1
                                break
                            end
                        end
                    end
                    s.step_ticks = if s.turned then 2 else 4
                end
                c.panel_x, c.panel_y = me.panel_x, me.panel_y
                c:present()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local FIRERATN_ACTION = new.action {
    id = "fireratn/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ActTimer)
        if me.step_init == 0 then
            me:set_animation(anims.THROW_LOW)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 12 then
            battle.play_sound(ZAPRING_SOUND)
            -- ROM 0x080B2C58: always evict existing class-1 obstacle before spawning, even on occupied solid panels!
            local old = field.object_slot(me.alliance, 3)
            if old then
                old.hp = 0
                obstacle.unregister(old)
            end
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) and field.solid(sx, me.panel_y) then
                local r = battle.spawn(FIRERATN_OBJ_KIND)
                if r then
                    r.panel_x, r.panel_y = sx, me.panel_y
                    r.alliance, r.flip = me.alliance, me.flip
                    r.element = 0
                    r:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    obstacle.register(r, me.alliance, 1)
                end
            end
        elseif s.timer >= 34 then
            me:exit_attack()
        end
    end,
}

local chips: { [string]: Chip } = {
    fireratn = {
        action = FIRERATN_ACTION,
        codes = { "B", "F", "H", "M", "Y" },
        element = "null",
        family = "fire",
        class = "standard",
        rarity = 2,
        mb = 35,
        damage = 230,
        hit_param = 0,
        lockout = 10,
        flags = { "has_damage", "standard_library", "library" },
    },
}

return chips
