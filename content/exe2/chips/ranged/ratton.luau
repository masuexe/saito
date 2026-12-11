--!strict
-- EXE2 Ratton1..3 (Chips 57..59, `Atk55` `20/30/40` HP) & FireRat (Chip 60, `Atk76` `200`-HP Class-1 Heat-ignited!).

local anims = require("../../lib/anims")
local collision = require("../../rules/collision")
local panels = require("@exelib/panels")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")

local RATTON_SPRITE = asset.sprite("ratton") -- `"10-0d"` (`anim 0..2`)
local FIRERAT_SPRITE = asset.sprite("firerat") -- `"0c-30"`

local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 29 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }

local BLAST_SOUND = asset.sound("hit-bomb") -- SFX `0x76`
local ZAPRING_SOUND = asset.sound("zapring") -- SFX `0xB0`
local FLAME_SOUND = asset.sound("flamethrower")

type ActTimer = { timer: number }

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

return {
    ratton1 = ratton1,
    ratton2 = ratton2,
    ratton3 = ratton3,
    firerat = firerat,
}
