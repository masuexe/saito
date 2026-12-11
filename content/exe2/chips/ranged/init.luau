--!strict
-- EXE2 Ranged, Multi-Hit, Homing, Tornado/Twister/Blower, Burner, Spice, Sparker & CrsShld (28 chips, verified against AE2E `bn2.gba`):
--   ratton1, ratton2, ratton3, firerat, doubndl, tripndl, quadndl, trident,
--   zapring1, zapring2, zapring3, yo-yo1, yo-yo2, yo-yo3, magbomb1, magbomb2, magbomb3,
--   tornado, twister, blower, burner, spice1, spice2, spice3, sparker,
--   crsshld1, crsshld2, crsshld3.

local anims = require("../lib/anims")
local api = require("../rules/api")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local hitbox = require("../lib/hitbox")
local looks = require("@exelib/looks")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")
local panels = require("@exelib/panels")

local RATTON_SPRITE = asset.sprite("ratton") -- `"10-0d"` (`anim 0..2`)
local FIRERAT_SPRITE = asset.sprite("firerat") -- `"0c-30"`
local TRIDENT_SPRITE = asset.sprite("arrows-bow") -- `"0c-15"` (`anim 0..2` bow, `anim 3..5` Needles/Trident)
local ZAPRING_SPRITE = asset.sprite("zapring-ring") -- `"10-06"`
local YOYO_BLADE_SPRITE = asset.sprite("yoyo-blade") -- `"10-36"`
local MAGBOMB_SPRITE = asset.sprite("magbomb") -- `"0c-27"`
local TORNADO_SPRITE = asset.sprite("tornado") -- `"0c-2e"` (`pal 1/3/0`)
local TWISTER_SPRITE = asset.sprite("twister") -- `"0c-18"`
local CRSSHLD_SPRITE = asset.sprite("crsshld") -- `"0c-2f"` (`pal 0/1/2`)

local YOYO_ARM = attachment.look { sprite = asset.sprite("yoyo-arm"), palette = 0 } -- `"0c-2b"`
local TWISTER_ARM = attachment.look { sprite = TWISTER_SPRITE, palette = 0 }
local TRIDENT_BOW = attachment.look { sprite = TRIDENT_SPRITE, palette = 0 }

local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 29 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local MAGBOMB_FIELD_FX = new.effect { sprite = asset.sprite("magbomb-field"), anim = 0, palette = 0, steps = 9 }
local MAGBOMB_FIELD_LOOP_FX = new.effect { sprite = asset.sprite("magbomb-field"), anim = 1, palette = 0, steps = 30 }
local BURNER_PILLAR_FX = new.effect { sprite = asset.sprite("heatman-pillar"), anim = 1, palette = 0, steps = 20 }
local SPICE_SPORE_FX = new.effect { sprite = asset.sprite("spice-bloom"), anim = 0, palette = 0, steps = 15 }
local SPARKER_FX = new.effect { sprite = asset.sprite("sparker-fx"), anim = 0, palette = 0, steps = 30 } -- AE2E `Eff00[0x46]`: `"10-54"`

local SPREADER_SOUND = asset.sound("spreader") -- SFX `0x7D`
local THROW_SOUND = asset.sound("minibomb-throw") -- SFX `0x77`
local BLAST_SOUND = asset.sound("hit-bomb") -- SFX `0x76`
local ZAPRING_SOUND = asset.sound("zapring") -- SFX `0xB0`
local SPICE_BLOOM_SOUND = asset.sound("spice-bloom") -- AE2E `Atk4E_SpiceSpores`: SFX `0x10D`
local YOYO_SOUND = asset.sound("yoyo-spin") -- SFX `0xBD`
local MAGBOMB_LAND_SOUND = asset.sound("barrier") -- SFX `0x8F`
local TWISTER_SOUND = asset.sound("twister") -- SFX `0xC9`
local HEAT_PILLAR_SOUND = asset.sound("heat-pillar") -- SFX `0x80` (`Burner`)
local FLAME_SOUND = asset.sound("flamethrower")
local LIGHTNING_SOUND = asset.sound("lightning") -- SFX `0xBB` (`Sparker`)
local SHIELD_SOUND = asset.sound("shield") -- SFX `0x8C`
local CURSE_BITE_SOUND = asset.sound("curse-bite") -- SFX `0x111`

local PARALYZE_90 = statuses.paralyze
local IMMOBILIZE_300 = statuses.immobilize_300

type ActTimer = { timer: number }

-- =============================================================================
-- 1. Ratton1..3 (Chips 57..59, `Atk55` `20/30/40` HP) & FireRat (Chip 60, `Atk76` `200`-HP Class-1 Heat-ignited!)
-- =============================================================================
type RattonState = {
    tier: number,
    turned: boolean,
    dy: number,
}

local RATTON_HPS: { [number]: number } = { [1] = 20, [2] = 30, [3] = 40 }
local RATTON_SPEEDS: { [number]: number } = { [1] = 0x03_0000, [2] = 0x04_0000, [3] = 0x05_0000 }

local RATTON_KIND = new.kind {
    id = "ranged/ratton",
    pool = "attack",
    state = { tier = "u8", turned = "bool", dy = "i8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: RattonState
            local tier = math.clamp(s.tier, 1, 3)
            me.visible = true
            local sprite = me.sprite
            sprite:load(RATTON_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = tier - 1
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local hp = RATTON_HPS[tier] or 20
            me.hp, me.max_hp = hp, hp
            s.turned = false
            s.dy = 0
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack_object, collision.everything, 2)
            me.collision:set_hit_effect(sparks.blast)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            local raw_flags = c.hit_flags
            local raw_elems = c.damage_elements
            if me:take_damage(0) < 0 then
                me.hp = 0
            end
            me:hit_spark()
            local break_hit = bit32.btest(raw_flags, 0x00000002) or bit32.btest(raw_elems, 0x10)
            if battle.over() or me.hp <= 0 or break_hit or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                battle.effect(me.pos, PUFF_FX)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            -- Hit an enemy actor/obstacle (`0x3F800000`) -> explode!
            if bit32.btest(raw_flags, 0x3F800000) then
                c:set_region(nil)
                battle.effect(me.pos, BLAST_FX)
                battle.play_sound(BLAST_SOUND)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: RattonState
            local spd = RATTON_SPEEDS[s.tier] or 0x04_0000
            if not s.turned then
                local opp_side = bit32.bxor(me.alliance, 1)
                for _, opp in battle.alive_actors(opp_side) do
                    if opp.panel_x == me.panel_x and opp.panel_y ~= me.panel_y and not opp:status("dead") then
                        s.turned = true
                        s.dy = if opp.panel_y > me.panel_y then 1 else -1
                        me:set_coordinates_from_panel()
                        me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                        break
                    end
                end
            end
            local p = me.pos
            if s.turned then
                me.pos = Vec3.new(p.x, int.i32(p.y + s.dy * 0x02_8000), 0)
            else
                me.pos = Vec3.new(int.i32(p.x + me.facing * spd), p.y, 0)
            end
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_ratton_action(id: string, tier: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.THROW_ARM)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 11 then
                battle.play_sound(ZAPRING_SOUND)
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) and field.solid(sx, me.panel_y) then
                    local r = battle.spawn(RATTON_KIND)
                    if r then
                        r.panel_x, r.panel_y = sx, me.panel_y
                        r.alliance, r.flip = me.alliance, me.flip
                        r.element = 0
                        r:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(r.state :: RattonState).tier = tier
                    end
                end
            elseif s.timer >= 34 then
                me:exit_attack()
            end
        end,
    }
end

-- FireRat (`Atk76` `0x080B547C`): Class-1 `200`-HP `"0c-30"` obstacle (`6000`f);
-- ignites on Heat hit (`element_damage(1) > 0`) and charges (with 90° turn) for `200` Null (`element = 0`)!
type FireRatState = { ignited: boolean, turned: boolean, dy: number, charge_dmg: number }

local FIRERAT_KIND = new.kind {
    id = "ranged/firerat",
    pool = "attack",
    state = { ignited = "bool", turned = "bool", dy = "i8", charge_dmg = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.check(me.panel_x, me.panel_y, 0x10, panels.OCCUPIED) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(FIRERAT_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 200, 200
            me.timer = 6000
            local s = me.state :: FireRatState
            s.ignited = false
            s.turned = false
            s.dy = 0
            s.charge_dmg = me.damage
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 0)
            me.collision.self_damage = 0
            me.collision:set_region(regions.single)
            me.collision:present()
            obstacle.register(me, me.alliance, 1)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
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
            local s = me.state :: FireRatState
            if not s.ignited then
                local fire_dmg = c:element_damage(1)
                if me:take_damage(0) < 0 then
                    me.hp = 0
                end
                me:hit_spark()
                if fire_dmg > 0 then
                    s.ignited = true
                    obstacle.unregister(me)
                    me.anim, me.anim_loaded = 1, 0xFF
                    -- AE2E `Atk76`: deals `200` Null (`element = 0`), NOT Heat!
                    me.element = 0
                    me:set_damage_word(int.u32(s.charge_dmg + me.stamina * 0x10000))
                    me:setup_collision(collision.attack, collision.hits_navis, 3)
                    c:set_hit_effect(sparks.blast)
                    c:set_region(regions.single)
                    battle.play_sound(FLAME_SOUND)
                elseif me.hp <= 0 or me.timer <= 1 then
                    c:set_region(nil)
                    obstacle.unregister(me)
                    battle.effect(me.pos, PUFF_FX)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                else
                    me.timer -= 1
                end
                c:present()
                me:update_sprite()
                return
            end

            me:hit_spark()
            if c.hit_flags ~= 0 then
                c:set_region(nil)
                battle.effect(me.pos, BLAST_FX)
                battle.play_sound(BLAST_SOUND)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if not s.turned then
                local opp_side = bit32.bxor(me.alliance, 1)
                for _, opp in battle.alive_actors(opp_side) do
                    if opp.panel_x == me.panel_x and opp.panel_y ~= me.panel_y and not opp:status("dead") then
                        s.turned = true
                        s.dy = if opp.panel_y > me.panel_y then 1 else -1
                        me:set_coordinates_from_panel()
                        me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                        break
                    end
                end
            end
            local p = me.pos
            if s.turned then
                me.pos = Vec3.new(p.x, int.i32(p.y + s.dy * 0x05_0000), 0)
            else
                me.pos = Vec3.new(int.i32(p.x + me.facing * 0x08_0000), p.y, 0)
            end
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local FIRERAT_ACTION = new.action {
    id = "firerat/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ActTimer)
        if me.step_init == 0 then
            me:set_animation(anims.THROW_ARM)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 11 then
            battle.play_sound(ZAPRING_SOUND)
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) and field.solid(sx, me.panel_y) then
                local r = battle.spawn(FIRERAT_KIND)
                if r then
                    r.panel_x, r.panel_y = sx, me.panel_y
                    r.alliance, r.flip = me.alliance, me.flip
                    r.element = 0
                    r:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                end
            end
        elseif s.timer >= 34 then
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 2. DoubNdl / TripNdl / QuadNdl / Trident (Chips 53..56, AE2E `ChipAct23` `0x08087778` + `Atk24` `0x080A9C18`):
--    - Attaches `0c-15` bow (`anim 0` draw 24f -> `anim 1` fire every 20f -> `anim 2` retract 8f)
--      with MegaMan `anim 18/19/20`, `SFX 0x7D`.
--    - Spawns `0c-15` projectile at `(x + facing, y)` (`4`f/panel, `z = 24`, `sparks.breaking`):
--        `DoubNdl`: 2x `anim 3` (`hit_mod=0`), `TripNdl`: 3x `anim 3` (`hit_mod=0`),
--        `QuadNdl`: 4x `anim 4` (`hit_mod=0`), `Trident`: 3x `anim 5` (`hit_mod=1`).
-- =============================================================================
type NeedleProjState = { anim: number, hit_mod: number, step_tick: number }

local NEEDLE_PROJ_KIND = new.kind {
    id = "ranged/needle-proj",
    pool = "attack",
    state = { anim = "u8", hit_mod = "u8", step_tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: NeedleProjState
            me.visible = true
            local sp = me.sprite
            sp:load(TRIDENT_SPRITE)
            sp.shadow = "with_sprite"
            -- AE2E `Atk24` (`0x080A9CC4`): `"0c-15"` faces right natively (`SpriteSetFlip(alliance)`, no XOR).
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = s.anim, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            s.step_tick = 4
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, s.hit_mod)
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                field.highlight(me.panel_x, me.panel_y)
                c:present()
                return
            end
            local s = me.state :: NeedleProjState
            s.step_tick -= 1
            if s.step_tick == 0 then
                s.step_tick = 4
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            end
            field.highlight(me.panel_x, me.panel_y)
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type BowActionState = { timer: number, shots_left: number, stage: number }

local function make_bow_action(id: string, count: number, proj_anim: number, hit_mod: number): Action
    return new.action {
        id = id,
        state = { timer = "u16", shots_left = "u8", stage = "u8" },
        update = function(me: Object, s: BowActionState)
            if me.step_init == 0 then
                me:set_animation(anims.BOW_DRAW)
                attachment.attach(me, TRIDENT_BOW, "related", 0)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.shots_left = count
                s.timer = 24
                s.stage = 0
                me.step_init = 4
                return
            end
            s.timer -= 1
            if s.stage == 0 then
                if s.timer == 0 then
                    if s.shots_left > 0 then
                        s.shots_left -= 1
                        local tx = me.panel_x + me.facing
                        if field.valid(tx, me.panel_y) then
                            local n = battle.spawn(NEEDLE_PROJ_KIND)
                            if n then
                                n.panel_x, n.panel_y = tx, me.panel_y
                                n.alliance, n.flip = me.alliance, me.flip
                                n.element = 0
                                n:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                                local ns = n.state :: NeedleProjState
                                ns.anim = proj_anim
                                ns.hit_mod = hit_mod
                            end
                        end
                        me:set_animation(anims.BOW_FIRE)
                        me.anim_loaded = 0xFF
                        attachment.attach(me, TRIDENT_BOW, "related", 1)
                        battle.play_sound(SPREADER_SOUND)
                        s.timer = 20
                    else
                        me:set_animation(anims.BOW_RETRACT)
                        attachment.attach(me, TRIDENT_BOW, "related", 2)
                        s.stage = 1
                        s.timer = 8
                    end
                end
            else
                if s.timer == 0 then
                    me.related1 = nil
                    me:exit_attack()
                end
            end
        end,
    }
end

-- =============================================================================
-- 3. ZapRing1..3 (Chips 65..67): Fast Elec paralyzing ring (`90`f `statuses.paralyze`!)
-- =============================================================================
type RingState = { speed_px: number }

local ZAPRING_KIND = new.kind {
    id = "ranged/zapring",
    pool = "attack",
    state = { speed_px = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local z = me.pos.z
            me.visible = true
            local sprite = me.sprite
            sprite:load(ZAPRING_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, z)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.elec)
            me.collision.status_base = PARALYZE_90
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: RingState
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * s.speed_px * 0x01_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_zapring_action(id: string, speed_px: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.ZAPRING)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, YOYO_ARM, "related", 0)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 2 then
                battle.play_sound(ZAPRING_SOUND)
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local z = int.i32(me.pos.z + 0x18_0000)
                    local o = battle.spawn(ZAPRING_KIND, Vec3.new(0, 0, z))
                    if o then
                        o.panel_x, o.panel_y = sx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = 3
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(o.state :: RingState).speed_px = speed_px
                    end
                end
            elseif s.timer >= 21 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 4. Yo-Yo1..3 (Chips 74..76, `Atk44` `0x080ADEC4`):
--    `"10-36"` blade (`SFX 0xBD` once on throw, smooth `±5 px/f` for `16`f out / `16`f linger / `16`f return),
--    re-arms persistent `hit_mod = 1` collision on panel transitions & at `+8`f/`+16`f linger (`3` hits on peak panel),
--    highlights active panel in bounds, allows flying off-grid, and syncs MegaMan's action lock to the live Yo-Yo!
-- =============================================================================
local YOYO_SPEED = 0x05_0000
type YoYoState = { stage: number, tick: number, extra_hits: number, tier: number }

local function yoyo_step_x(me: Object, c: Collision, vx: number)
    local p = me.pos
    local nx = int.i32(p.x + vx)
    me.pos = Vec3.new(nx, p.y, p.z)
    local col = (field.panel_at(nx, 0, me.alliance))
    if col ~= me.panel_x then
        me.panel_x = col
        c.panel_x = col
        if field.valid(col, me.panel_y) then
            c:set_region(regions.single)
        else
            c:set_region(nil)
        end
    end
end

local YOYO_KIND = new.kind {
    id = "ranged/yoyo",
    pool = "attack",
    state = { stage = "u8", tick = "u8", extra_hits = "u8", tier = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                local owner = me.related1
                if owner and owner.related1 == me then
                    owner.related1 = nil
                end
                me:free()
                return
            end
            local s = me.state :: YoYoState
            me.visible = true
            local sprite = me.sprite
            sprite:load(YOYO_BLADE_SPRITE)
            sprite.palette = math.clamp(s.tier - 1, 0, 2)
            sprite.shadow = "ground"
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 4, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, me.pos.z)
            s.stage = 0
            s.tick = 0
            s.extra_hits = 0
            if not me:create_collision() then
                local owner = me.related1
                if owner and owner.related1 == me then
                    owner.related1 = nil
                end
                me:free()
                return
            end
            me:setup_collision(collision.slash, collision.hits_navis, 1)
            me.collision:set_hit_effect(sparks.shock)
            me.collision.panel_x, me.collision.panel_y = me.panel_x, me.panel_y
            if field.valid(me.panel_x, me.panel_y) then
                me.collision:set_region(regions.single)
                field.highlight(me.panel_x, me.panel_y)
            else
                me.collision:set_region(nil)
            end
            me.collision:present()
            battle.play_sound(YOYO_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            local owner = me.related1
            local interrupted = not owner
                or not owner.active
                or owner:status("dead")
                or not owner:status("using_action")
                or type(owner:navi_action()) == "string"
            if battle.over() or interrupted then
                if owner and owner.related1 == me then
                    owner.related1 = nil
                end
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            if battle.dimmed() then
                if c.region ~= nil and field.valid(me.panel_x, me.panel_y) then
                    field.highlight(me.panel_x, me.panel_y)
                end
                c:present()
                return
            end
            local s = me.state :: YoYoState
            s.tick += 1
            if s.stage == 0 then
                yoyo_step_x(me, c, me.facing * YOYO_SPEED)
                if s.tick >= 16 then
                    s.stage = 1
                    s.tick = 0
                    s.extra_hits = 0
                end
            elseif s.stage == 1 then
                -- Peak linger: already armed on arrival; re-arm at `+8`f and `+16`f (`hit_mod = 1`) for 3 peak hits!
                if s.tick >= 8 then
                    s.tick = 0
                    s.extra_hits += 1
                    if field.valid(me.panel_x, me.panel_y) then
                        c:set_region(regions.single)
                    else
                        c:set_region(nil)
                    end
                    if s.extra_hits >= 2 then
                        s.stage = 2
                    end
                end
            else
                yoyo_step_x(me, c, -me.facing * YOYO_SPEED)
                if s.tick >= 16 then
                    if owner and owner.related1 == me then
                        owner.related1 = nil
                    end
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            if c.region ~= nil and field.valid(me.panel_x, me.panel_y) then
                field.highlight(me.panel_x, me.panel_y)
            end
            c:present()
            me:update_sprite()
        else
            local owner = me.related1
            if owner and owner.related1 == me then
                owner.related1 = nil
            end
            me:destroy()
        end
    end,
}

local function make_yoyo_action(id: string, tier: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.ZAPRING)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            if s.timer == 0 then
                s.timer = 1
                local sx = int.u8(me.panel_x + me.facing)
                local y = battle.spawn(YOYO_KIND, Vec3.new(0, 0, int.i32(me.pos.z + 0x08_0000)))
                if y then
                    y.panel_x, y.panel_y = sx, me.panel_y
                    y.alliance, y.flip = me.alliance, me.flip
                    y.element = 0
                    y.related1 = me
                    y:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    ;(y.state :: YoYoState).tier = tier
                    me.related1 = y
                else
                    me:exit_attack()
                end
                return
            end
            local yo = me.related1
            if yo == nil or not yo.active then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 5. MagBomb1..3 (Chips 77..79, `Atk63` `0x080B2658`):
--    `"0c-27"` thrown `3` panels ahead (`45`f arc, `SFX 0x77`) -> `SFX 0x8F` + `0c-2c` `anim 0` (`9`f)
--    -> `7`f wait -> `30`f persistent `hit_mod = 0` no-spark Elec hitbox (`1x1` / `1x3` / `+`) + `0c-2c` `anim 1` (`300`f `immobilize_300`)!
-- =============================================================================
local MAGBOMB_REGIONS: { [number]: Region } = {
    [1] = regions.single,
    [2] = regions.wide,
    [3] = regions.plus,
}

type MagBombState = { land_px: number, land_py: number, ticks_left: number, vz: number, tier: number, stage: number }

local MAGBOMB_KIND = new.kind {
    id = "ranged/magbomb",
    pool = "attack",
    state = { land_px = "i8", land_py = "i8", ticks_left = "u8", vz = "i32", tier = "u8", stage = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: MagBombState
            me.visible = true
            local sprite = me.sprite
            sprite:load(MAGBOMB_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = 0
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks_left = 45
            s.vz = 0x02_72EF
            s.stage = 0
            me.vel = Vec3.new(me.facing * 0x02_C000, 0, 0x02_72EF)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local s = me.state :: MagBombState
            if s.stage == 2 then
                local c = me.collision
                c:remove()
                if battle.over() then
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
                if c.hit_flags ~= 0 then
                    c:set_region(nil)
                end
                if battle.dimmed() then
                    c:present()
                    return
                end
                s.ticks_left -= 1
                if s.ticks_left <= 0 then
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
                c:present()
                return
            end
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            if s.stage == 1 then
                s.ticks_left -= 1
                if s.ticks_left > 0 then
                    return
                end
                local region = MAGBOMB_REGIONS[s.tier] or regions.single
                battle.region_effects(me.panel_x, me.panel_y, region, me.alliance, MAGBOMB_FIELD_LOOP_FX, 0)
                if not me:create_collision() then
                    me:set_lifecycle("destroy")
                    return
                end
                me.element = 3
                me:setup_collision(collision.thrown, collision.hits_navis, 0)
                me.collision:set_hit_effect(nil)
                me.collision.status_base = IMMOBILIZE_300
                me.collision.panel_x, me.collision.panel_y = me.panel_x, me.panel_y
                me.collision:set_region(region)
                me.collision:present()
                s.stage = 2
                s.ticks_left = 30
                return
            end
            s.ticks_left -= 1
            if s.ticks_left > 0 then
                s.vz = int.i32(s.vz - 0x2800)
                local p = me.pos
                local nz = int.i32(p.z + s.vz)
                if nz > 0 then
                    me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, nz)
                    me:update_sprite()
                    return
                end
            end
            local lx, ly = s.land_px, s.land_py
            me.visible = false
            if field.valid(lx, ly) and field.solid(lx, ly) then
                local region = MAGBOMB_REGIONS[s.tier] or regions.single
                me.panel_x, me.panel_y = lx, ly
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                battle.play_sound(MAGBOMB_LAND_SOUND)
                battle.region_effects(lx, ly, region, me.alliance, MAGBOMB_FIELD_FX, 0)
                s.stage = 1
                s.ticks_left = 7
                return
            end
            local cx, cy = me.pos.x, me.pos.y
            if field.valid(lx, ly) then
                cx, cy = field.center(lx, ly)
            end
            battle.effect(Vec3.new(cx, cy, 0), PUFF_FX)
            me:set_lifecycle("destroy")
        else
            me:destroy()
        end
    end,
}

local function make_magbomb_action(id: string, tier: number): Action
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
                local o = battle.spawn(MAGBOMB_KIND, origin)
                if o then
                    o.panel_x, o.panel_y = me.panel_x, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 3
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    local st = o.state :: MagBombState
                    st.land_px = me.panel_x + me.facing * 3
                    st.land_py = me.panel_y
                    st.tier = tier
                end
            elseif s.timer >= 22 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 6. Tornado (61, Null), Twister (62, Wood), Blower (63, Fire):
--    `8` continuous `4`f hit windows `2` panels ahead (`"0c-2e"` unmirrored vortex, `"0c-18"` arm `0->1->2->3`,
--    `hit_mod = 1`, `sparks.shock` for Null Tornado, `SFX 0xC9` once on spawn, NO terrain multiplier!).
-- =============================================================================
type VortexState = { tick: number, style: number }
local VORTEX_KIND = new.kind {
    id = "ranged/vortex",
    pool = "attack",
    state = { tick = "u8", style = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: VortexState
            s.tick = 0
            me.visible = true
            local sprite = me.sprite
            sprite:load(TORNADO_SPRITE)
            -- AE2E `0x080AE97C`: Tornado `pal 1` white, Twister `pal 3` green, Blower `pal 0` red; SpriteNoMirrorFlip.
            sprite.palette = if s.style == 0 then 1 elseif s.style == 1 then 3 else 0
            sprite.shadow = "with_sprite"
            sprite:set_flip(0)
            looks.by_console(sprite, "hflip", false, true)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 1)
            local hit_fx = if me.element == 0 then sparks.shock else sparks.of_element(me.element)
            me.collision:set_hit_effect(hit_fx)
            me.collision.panel_x, me.collision.panel_y = me.panel_x, me.panel_y
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(TWISTER_SOUND)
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
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: VortexState
            s.tick += 1
            if s.tick >= 32 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.tick % 4 == 0 then
                c:set_region(regions.single)
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_vortex_action(id: string, elem: number, style: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.TWISTER_WINDUP)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, TWISTER_ARM, "related", 0)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 11 then
                me:set_animation(anims.TWISTER_OPEN)
                attachment.attach(me, TWISTER_ARM, "related", 1)
            elseif s.timer == 12 then
                me:set_animation(anims.TWISTER_HOLD)
                attachment.attach(me, TWISTER_ARM, "related", 2)
                local tx = me.panel_x + me.facing * 2
                if field.valid(tx, me.panel_y) then
                    local o = battle.spawn(VORTEX_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = elem
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(o.state :: VortexState).style = style
                    end
                end
            elseif s.timer == 44 then
                me:set_animation(anims.TWISTER_CLOSE)
                attachment.attach(me, TWISTER_ARM, "related", 3)
            elseif s.timer >= 49 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 7. Burner (Chip 64, `Atk4B` `0x080AEB6C`), Spice1..3 (Chips 68..70, `Atk4E` `0x080AF0C8`),
--    and Sparker (Chip 253, `ChipAct48` `0x080888B0`)!
-- =============================================================================
local BURNER_ACTION = new.action {
    id = "burner/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ActTimer)
        if me.step_init == 0 then
            me:set_animation(anims.THROW_ARM)
            me:set_status("using_action", true)
            if field.solid(me.panel_x, me.panel_y) then
                if me.has_collision then
                    me.collision:set_region(nil)
                end
                -- AE2E `ChipAct31_Burner` (`0x08087E60`): erupt `"10-18"` Heat pillar on MegaMan's OWN panel first!
                local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                hitbox.spawn(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 1, -- fire
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.fire,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = bit32.band(word, 0xFFFF),
                    stamina = bit32.rshift(word, 16),
                    hit_mod = 3,
                    active = 15,
                })
                battle.region_effects(me.panel_x, me.panel_y, regions.single, me.alliance, BURNER_PILLAR_FX, 0)
                battle.play_sound(HEAT_PILLAR_SOUND)
            end
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 10 then
            -- 10f later (`0x08087F0A`): erupt on the 4 solid orthogonal neighbor panels `(x+-1, y), (x, y+-1)`!
            local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            local dmg = bit32.band(word, 0xFFFF)
            local stam = bit32.rshift(word, 16)
            local neighbors = { { 1, 0 }, { -1, 0 }, { 0, 1 }, { 0, -1 } }
            for _, off in neighbors do
                local nx, ny = me.panel_x + off[1], me.panel_y + off[2]
                if field.valid(nx, ny) and field.solid(nx, ny) then
                    hitbox.spawn(me, {
                        panel_x = nx,
                        panel_y = ny,
                        element = 1, -- fire
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.fire,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = dmg,
                        stamina = stam,
                        hit_mod = 3,
                        active = 15,
                    })
                    battle.region_effects(nx, ny, regions.single, me.alliance, BURNER_PILLAR_FX, 0)
                end
            end
            battle.play_sound(HEAT_PILLAR_SOUND)
        elseif s.timer >= 28 then
            if me.has_collision then
                me.collision:set_region(regions.single)
                me:update_collision_panels()
            end
            me.attack_lockout = math.max(me.attack_lockout, 48)
            me:exit_attack()
        end
    end,
}

-- Spice1..3 (`Atk4E` `0x080AF0C8..0x080AF190`): sweeps columns `1..6` (`8`f/col) erupting
-- `"10-4e"` Wood spores (`hit_mod = 1`, `r4 = 0x0102FE01`) ONLY on Grass panels (`0` hits if no Grass)!
type SpiceSweepState = { col: number, tick: number }

local SPICE_SWEEP_KIND = new.kind {
    id = "ranged/spice-sweep",
    pool = "attack",
    state = { col = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = false
            local s = me.state :: SpiceSweepState
            s.col = 1
            s.tick = 0
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: SpiceSweepState
            if s.tick == 0 then
                local cx = if me.alliance == 0 then s.col else (7 - s.col)
                local any_col_grass = false
                for py = 1, 3 do
                    local p = field.panel(cx, py)
                    if p and p.kind == "grass" then
                        any_col_grass = true
                        hitbox.spawn(me, {
                            panel_x = cx,
                            panel_y = py,
                            element = 4, -- wood
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.wood,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 1,
                        })
                        local fx_x, fx_y = field.center(cx, py)
                        battle.effect(Vec3.new(fx_x, fx_y, 0), SPICE_SPORE_FX)
                    end
                end
                if any_col_grass then
                    battle.play_sound(SPICE_BLOOM_SOUND)
                end
            end
            s.tick += 1
            if s.tick >= 8 then
                s.tick = 0
                s.col += 1
                if s.col > 6 then
                    me:set_lifecycle("destroy")
                end
            end
        else
            me:destroy()
        end
    end,
}

local function make_spice_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, _s: ActTimer)
            -- AE2E `ChipAct32_Spice` (`0x08087F9C`): keeps idle animation, erupts immediately, sets 64f lockout!
            local sw = battle.spawn(SPICE_SWEEP_KIND)
            if sw then
                sw.panel_x, sw.panel_y = me.panel_x, me.panel_y
                sw.alliance, sw.flip = me.alliance, me.flip
                sw.element = 4
                sw:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
            end
            me.attack_lockout = math.max(me.attack_lockout, 64)
            me:exit_attack()
        end,
    }
end

-- Sparker (`Chip 253`, AE2E `ChipAct48` `0x080888B0`):
-- Elec Style gate (`api.style_element == "elec"`), charges `+1` Elec dmg every `2`f while `A` held (max `+100`),
-- Sparker (`ChipAct48` `0x080888B0..0x0808899C`): Elec-Style gated!
-- While holding A (`0x08088904`), drains `1` caster HP every `2`f (stopping at `1` HP, NO +100 cap!),
-- flashing white and adding `+1` Elec damage per `1` HP drained. On A release, plays `anim 54` (`0x36`),
-- fires `3x3` (`regions.square`, AE2E region `0x0E`) around caster with `"10-54"` (`Eff00[0x46]`) & `SFX 0xBB`,
-- then holds `30`f (`0x1E`)!
type SparkerState = { timer: number, drain_tick: number, drained: number, phase: number, fizzle: boolean }

local SPARKER_ACTION = new.action {
    id = "sparker/action",
    state = { timer = "u16", drain_tick = "u8", drained = "u16", phase = "u8", fizzle = "bool" },
    update = function(me: Object, s: SparkerState)
        if me.step_init == 0 then
            if api.style_element(me.alliance) ~= "elec" then
                api.start_fizzle(me)
                s.timer = 0
                s.drain_tick = 0
                s.drained = 0
                s.phase = 0
                s.fizzle = true
                me.step_init = 4
                return
            end
            me:set_animation(anims.idle(me))
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            s.drain_tick = 1
            s.drained = 0
            s.phase = 0
            s.fizzle = false
            me.step_init = 4
            return
        end
        if s.fizzle then
            s.timer += 1
            if s.timer >= 10 then
                me:exit_attack()
            end
            return
        end
        if s.phase == 0 then
            -- Charge loop (`0x08088904`): drain 1 HP & add +1 Elec damage every 2f down to 1 HP!
            s.drain_tick -= 1
            if s.drain_tick == 0 then
                s.drain_tick = 2
                me.sprite.color_shader = 0x03DE -- AE2E `0x080022F8` `SpriteForceYellowPalette`
                if me.hp > 1 then
                    me.hp = me.hp - 1
                    s.drained += 1
                end
            else
                me.sprite.color_shader = 0
            end
            if not me:held("a") then
                me.sprite.color_shader = 0
                me:set_animation(anims.KUNAI_THROW) -- AE2E `0x08088930`: `anim 0x36` (54)
                s.phase = 1
                s.timer = 0
            end
            return
        end
        if s.phase == 1 then
            s.timer += 1
            -- Fires on tick 1 of `anim 54` (`SpriteAnimFlags & 0x81`, `0x08088940`)
            local dmg = math.min(9999, me.attack_damage + s.drained + bit32.band(me.extra, 0xFFFF))
            battle.play_sound(LIGHTNING_SOUND)
            hitbox.spawn(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 3, -- elec
                z = 0,
                region = regions.square,
                hit_effect = sparks.elec,
                target = collision.hits_navis,
                self_type = collision.attack,
                damage = dmg,
                stamina = me.hit_param,
                hit_mod = 3,
            })
            battle.region_effects(me.panel_x, me.panel_y, regions.square, me.alliance, SPARKER_FX, 0)
            s.phase = 2
            s.timer = 0
            return
        end
        s.timer += 1
        if s.timer >= 30 then
            me.sprite.white = false
            me.attack_lockout = math.max(me.attack_lockout, 1)
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 8. CrsShld1..3 (Chips 85..87, `0x080873CA` `sub=3..5` & `Atk4F` `0x080AF1F0`):
--    `26`f Guard (`"0c-2f"` `pal 0/1/2`, `SFX 0x8C`); ONLY if struck while guarding fires
--    `12 px/f` counter jaw (`SFX 0x111` `curse-bite`, `130/170/210` Null)!
-- =============================================================================
type CrsBiteState = { pal: number }

local CRSSHLD_BITE_KIND = new.kind {
    id = "ranged/crsshld-bite",
    pool = "attack",
    state = { pal = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(CRSSHLD_SPRITE)
            sprite.palette = (me.state :: CrsBiteState).pal
            sprite.shadow = "with_sprite"
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 3, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x0C_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(CURSE_BITE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0C_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type CrsActState = { timer: number, bit: boolean }

local function make_crsshld_action(id: string, pal: number): Action
    local look = attachment.look { sprite = CRSSHLD_SPRITE, palette = pal }
    return new.action {
        id = id,
        state = { timer = "u16", bit = "bool" },
        update = function(me: Object, s: CrsActState)
            if me.step_init == 0 then
                me:set_animation(anims.idle(me))
                me:set_status("guard", true)
                me:set_status("using_action", true)
                attachment.attach(me, look, "related", 0)
                battle.play_sound(SHIELD_SOUND)
                s.timer = 0
                s.bit = false
                me.step_init = 4
                return
            end
            s.timer += 1
            if not s.bit and me.collision.guard_dirs ~= 0 then
                s.bit = true
                me.related1 = nil
                me:set_status("guard", false)
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local b = battle.spawn(CRSSHLD_BITE_KIND)
                    if b then
                        b.panel_x, b.panel_y = sx, me.panel_y
                        b.alliance, b.flip = me.alliance, me.flip
                        b.element = 0
                        b:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(b.state :: CrsBiteState).pal = pal
                    end
                end
                s.timer = 16
            end
            if (not s.bit and s.timer >= 26) or (s.bit and s.timer >= 26) then
                me.related1 = nil
                me:set_status("guard", false)
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- Chip Definitions (28 chips)
-- =============================================================================
local ratton1: Chip = {
    action = make_ratton_action("ratton1/action", 1),
    codes = { "H", "I", "J", "K", "L", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 26,
    damage = 70,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local ratton2: Chip = {
    action = make_ratton_action("ratton2/action", 2),
    codes = { "J", "K", "L", "M", "N", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 32,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local ratton3: Chip = {
    action = make_ratton_action("ratton3/action", 3),
    codes = { "L", "M", "N", "O", "P", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 38,
    damage = 90,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local firerat: Chip = {
    action = FIRERAT_ACTION,
    codes = { "B", "F", "G", "H", "R", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 3,
    mb = 30,
    damage = 200,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local doubndl: Chip = {
    action = make_bow_action("doubndl/action", 2, 3, 0),
    codes = { "A", "C", "F", "I", "J", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 18,
    damage = 50,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local tripndl: Chip = {
    action = make_bow_action("tripndl/action", 3, 3, 0),
    codes = { "C", "I", "M", "T", "V", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 50,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local quadndl: Chip = {
    action = make_bow_action("quadndl/action", 4, 4, 0),
    codes = { "C", "H", "I", "P", "U", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 30,
    damage = 50,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local trident: Chip = {
    action = make_bow_action("trident/action", 3, 5, 1),
    codes = { "E", "I", "K", "O", "T", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 30,
    damage = 60,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local zapring1: Chip = {
    action = make_zapring_action("zapring1/action", 10),
    codes = { "A", "M", "P", "Q", "W", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 0,
    mb = 12,
    damage = 20,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local zapring2: Chip = {
    action = make_zapring_action("zapring2/action", 14),
    codes = { "B", "G", "N", "R", "S", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 1,
    mb = 16,
    damage = 30,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local zapring3: Chip = {
    action = make_zapring_action("zapring3/action", 18),
    codes = { "C", "E", "O", "T", "Z", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 20,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local yo_yo1: Chip = {
    action = make_yoyo_action("yo-yo1/action", 1),
    codes = { "C", "E", "R", "T", "V", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 0,
    mb = 36,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local yo_yo2: Chip = {
    action = make_yoyo_action("yo-yo2/action", 2),
    codes = { "A", "G", "J", "K", "N", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 1,
    mb = 40,
    damage = 50,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local yo_yo3: Chip = {
    action = make_yoyo_action("yo-yo3/action", 3),
    codes = { "D", "I", "M", "S", "Y", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 44,
    damage = 60,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local magbomb1: Chip = {
    action = make_magbomb_action("magbomb1/action", 1),
    codes = { "F", "G", "J", "M", "N", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 0,
    mb = 10,
    damage = 80,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local magbomb2: Chip = {
    action = make_magbomb_action("magbomb2/action", 2),
    codes = { "B", "D", "I", "R", "T", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 1,
    mb = 14,
    damage = 100,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local magbomb3: Chip = {
    action = make_magbomb_action("magbomb3/action", 3),
    codes = { "H", "K", "O", "Q", "S", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 18,
    damage = 120,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local tornado: Chip = {
    action = make_vortex_action("tornado/action", 0, 0),
    codes = { "E", "J", "L", "M", "Q", "*" },
    element = "null",
    family = "wind",
    class = "standard",
    rarity = 3,
    mb = 22,
    damage = 20,
    hit_param = 0,
    lockout = 8,
    flags = { "has_damage", "standard_library", "library" },
}

local twister: Chip = {
    action = make_vortex_action("twister/action", 4, 1),
    codes = { "N", "O", "T", "U", "Y", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 2,
    mb = 22,
    damage = 20,
    hit_param = 0,
    lockout = 8,
    flags = { "has_damage", "standard_library", "library" },
}

local blower: Chip = {
    action = make_vortex_action("blower/action", 1, 2),
    codes = { "P", "R", "T", "W", "Z", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 2,
    mb = 22,
    damage = 20,
    hit_param = 0,
    lockout = 8,
    flags = { "has_damage", "standard_library", "library" },
}

local burner: Chip = {
    action = BURNER_ACTION,
    codes = { "A", "B", "F", "L", "S", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 2,
    mb = 28,
    damage = 150,
    hit_param = 0,
    lockout = 30,
    flags = { "has_damage", "standard_library", "library" },
}

local spice1: Chip = {
    action = make_spice_action("spice1/action"),
    codes = { "A", "C", "G", "Q", "T", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 0,
    mb = 14,
    damage = 100,
    hit_param = 0,
    lockout = 20,
    flags = { "has_damage", "standard_library", "library" },
}

local spice2: Chip = {
    action = make_spice_action("spice2/action"),
    codes = { "B", "E", "H", "J", "N", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 1,
    mb = 28,
    damage = 120,
    hit_param = 0,
    lockout = 20,
    flags = { "has_damage", "standard_library", "library" },
}

local spice3: Chip = {
    action = make_spice_action("spice3/action"),
    codes = { "D", "K", "M", "P", "Q", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 2,
    mb = 42,
    damage = 140,
    hit_param = 0,
    lockout = 20,
    flags = { "has_damage", "standard_library", "library" },
}

local sparker: Chip = {
    action = SPARKER_ACTION,
    codes = { "C", "E", "G", "K", "V", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 4,
    mb = 48,
    damage = 100,
    hit_param = 0,
    lockout = 30,
    flags = { "has_damage", "standard_library", "library" },
}

local crsshld1: Chip = {
    action = make_crsshld_action("crsshld1/action", 0),
    codes = { "A", "O", "P", "S", "Z", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 18,
    damage = 130,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local crsshld2: Chip = {
    action = make_crsshld_action("crsshld2/action", 1),
    codes = { "A", "O", "P", "T", "V", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 170,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local crsshld3: Chip = {
    action = make_crsshld_action("crsshld3/action", 2),
    codes = { "A", "O", "P", "U", "W", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 210,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

return {
    ratton1 = ratton1,
    ratton2 = ratton2,
    ratton3 = ratton3,
    firerat = firerat,
    doubndl = doubndl,
    tripndl = tripndl,
    quadndl = quadndl,
    trident = trident,
    zapring1 = zapring1,
    zapring2 = zapring2,
    zapring3 = zapring3,
    ["yo-yo1"] = yo_yo1,
    ["yo-yo2"] = yo_yo2,
    ["yo-yo3"] = yo_yo3,
    magbomb1 = magbomb1,
    magbomb2 = magbomb2,
    magbomb3 = magbomb3,
    tornado = tornado,
    twister = twister,
    blower = blower,
    burner = burner,
    spice1 = spice1,
    spice2 = spice2,
    spice3 = spice3,
    sparker = sparker,
    crsshld1 = crsshld1,
    crsshld2 = crsshld2,
    crsshld3 = crsshld3,
}
