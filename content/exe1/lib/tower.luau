--!strict
-- EXE1 Elemental Tower controller (`FireTowr`, `AquaTowr`, `WoodTowr`).
-- Act00_Chip09_TowerPunch (AREE 0x08057D44) -> Atk10_ElementTower (0x08070CF4) -> Eff05_TowerTrail (0x0807BD64).

local attachment = require("@exelib/attachment")
local obj_attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local sparks = require("./sparks")

local tower = {}

export type Spec = {
    id: string,
    element: string,
    sprite: SpriteAsset,
    spark: Spark,
    sound: Sound,
}

type TowerState = {
    phase: number,
    timer: number,
    damage: number,
    element: number,
    steps_left: number,
    dy: number,
}

type TrailState = {
    phase: number,
    timer: number,
    damage: number,
    element: number,
    hit: boolean,
}

local ELEM_NUM = {
    null = 0,
    fire = 1,
    aqua = 2,
    elec = 3,
    wood = 4,
}

local FIRE_TOWER = asset.sprite("fire-tower")
local AQUA_TOWER = asset.sprite("aqua-tower")
local WOOD_TOWER = asset.sprite("wood-tower")
local TOWER_ARM = attachment.look {
    sprite = asset.sprite("tower-arm"),
    palette = 0,
    attach_point = 7,
}

local CAST_SOUND = asset.sound("tower-cast")
local READY_SOUND = asset.sound("tower-ready")
local FIRE_SOUND = asset.sound("fire-tower")
local AQUA_SOUND = asset.sound("aqua-tower")
local WOOD_SOUND = asset.sound("wood-tower")

local HOLD_TICKS = 12

local function tower_sprite(elem: number): SpriteAsset
    if elem == 1 then
        return FIRE_TOWER
    elseif elem == 2 then
        return AQUA_TOWER
    else
        return WOOD_TOWER
    end
end

local function tower_spark(elem: number): Spark
    if elem == 1 then
        return sparks.fire
    elseif elem == 2 then
        return sparks.aqua
    else
        return sparks.wood
    end
end

local function tower_sound(elem: number): Sound
    if elem == 1 then
        return FIRE_SOUND
    elseif elem == 2 then
        return AQUA_SOUND
    else
        return WOOD_SOUND
    end
end

local function erupt_ticks(elem: number): number
    if elem == 1 then
        return 3 -- FireTowr a0: 3f
    elseif elem == 2 then
        return 20 -- AquaTowr a0: 20f
    else
        return 11 -- WoodTowr a0: 11f
    end
end

local function trail_hold_ticks(elem: number): number
    if elem == 1 then
        return 120 -- Eff05[3]: FireTowr a1 loop 120f
    elseif elem == 2 then
        return 12 -- Eff05[4]: AquaTowr a1 single pass 12f
    else
        return 2 -- Eff05[5]: WoodTowr a1 single pass 2f
    end
end

local function trail_fade_ticks(elem: number): number
    if elem == 1 then
        return 3 -- FireTowr a2: 3f
    elseif elem == 2 then
        return 20 -- AquaTowr a2: 20f
    else
        return 10 -- WoodTowr a2: 10f
    end
end

local trail_kind = new.kind {
    id = "tower-trail",
    pool = "effect",
    state = { phase = "u8", timer = "u16", damage = "u16", element = "u8", hit = "bool" },
    update = function(me: Object)
        local s = me.state :: TrailState
        if me.lifecycle == "destroy" or battle.over() then
            me:destroy()
            return
        end
        if me.lifecycle == "init" then
            if not me:create_collision() then
                me:free()
                return
            end
            me:set_coordinates_from_panel()
            me.sprite:load(tower_sprite(s.element))
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(1 - me.alliance)
            me.sprite:set_animation(1)
            me.visible = true
            me.element = s.element
            me:set_damage_word(s.damage)
            me:setup_collision(collision.attack, collision.ally_and_obstacle, 2)
            me.collision:set_hit_effect(tower_spark(s.element))
            s.phase = 0
            s.timer = trail_hold_ticks(s.element)
            s.hit = false
            me:set_lifecycle("update")
            me.collision:present()
            return
        end
        me.sprite:step()
        if s.phase == 0 then
            if not s.hit then
                me.collision:remove()
                if me.collision.hit_flags ~= 0 then
                    me:hit_spark()
                    s.hit = true
                end
            end
            s.timer -= 1
            if s.timer == 0 then
                if not s.hit then
                    me.collision:remove()
                    s.hit = true
                end
                me.sprite:set_animation(2)
                s.phase = 1
                s.timer = trail_fade_ticks(s.element)
            elseif not s.hit then
                me.collision:present()
            end
        else
            s.timer -= 1
            if s.timer == 0 then
                me:destroy()
            end
        end
    end,
}

local function spawn_trail(me: Object, s: TowerState)
    local t = battle.spawn(trail_kind, Vec3.zero)
    if t then
        t.alliance, t.flip = me.alliance, me.flip
        t.panel_x, t.panel_y = me.panel_x, me.panel_y
        local ts = t.state :: TrailState
        ts.damage, ts.element = s.damage, s.element
    end
end

local function homing_dy(me: Object): number
    local enemy = battle.player(1 - me.alliance)
    if enemy and enemy.active then
        if enemy.panel_y < me.panel_y then
            return -1
        elseif enemy.panel_y > me.panel_y then
            return 1
        end
    end
    return 0
end

local tower_kind = new.kind {
    id = "tower-pillar",
    pool = "attack",
    state = { phase = "u8", timer = "u16", damage = "u16", element = "u8", steps_left = "u8", dy = "i8" },
    update = function(me: Object)
        local s = me.state :: TowerState
        if me.lifecycle == "destroy" or battle.over() then
            me:destroy()
            return
        end
        if me.lifecycle == "init" then
            if not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            if not me:create_collision() then
                me:free()
                return
            end
            me:set_coordinates_from_panel()
            me.sprite:load(tower_sprite(s.element))
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(1 - me.alliance)
            me.sprite:set_animation(0)
            me.visible = true
            me.element = s.element
            me:set_damage_word(s.damage)
            me:setup_collision(collision.attack, collision.ally_and_obstacle, 2)
            me.collision:set_hit_effect(tower_spark(s.element))
            battle.play_sound(tower_sound(s.element))
            s.phase = 0
            s.timer = 0
            s.dy = homing_dy(me)
            me:set_lifecycle("update")
            return
        end
        if s.phase == 0 then
            me.sprite:step()
            s.timer += 1
            if s.timer >= erupt_ticks(s.element) then
                me.sprite:set_animation(1)
                s.phase = 1
                s.timer = 0
                me.collision.panel_x, me.collision.panel_y = me.panel_x, me.panel_y
                me.collision:present()
                field.highlight(me.panel_x, me.panel_y)
            end
            return
        end
        me.collision:remove()
        if me.collision.hit_flags ~= 0 then
            me:hit_spark()
            me:destroy()
            return
        end
        me.sprite:step()
        s.timer += 1
        if s.timer >= HOLD_TICKS then
            spawn_trail(me, s)
            if s.steps_left == 0 then
                me:destroy()
                return
            end
            local nx = me.panel_x + me.facing
            local ny = me.panel_y + s.dy
            if not field.valid(nx, ny) or not field.solid(nx, ny) then
                me:destroy()
                return
            end
            me.panel_x, me.panel_y = nx, ny
            me:set_coordinates_from_panel()
            me.collision.panel_x, me.collision.panel_y = nx, ny
            me.sprite:set_animation(0)
            battle.play_sound(tower_sound(s.element))
            s.steps_left -= 1
            s.dy = homing_dy(me)
            s.phase = 0
            s.timer = 0
            return
        end
        me.collision:present()
        field.highlight(me.panel_x, me.panel_y)
    end,
}

function tower.spawn(me: Object, x: number, y: number, element: number, damage: number, steps: number)
    if not field.valid(x, y) or not field.solid(x, y) then
        return
    end
    local o = battle.spawn(tower_kind, Vec3.zero)
    if o then
        o.alliance, o.flip = me.alliance, me.flip
        o.panel_x, o.panel_y = x, y
        local s = o.state :: TowerState
        s.damage, s.element, s.steps_left = damage, element, steps
    end
end

type ActionState = { timer: number, fired: boolean }

function tower.action(spec: Spec): Action
    local elem_num = ELEM_NUM[spec.element] or 0
    return new.action {
        id = spec.id,
        state = { timer = "u16", fired = "bool" },
        update = function(me: Object, s: ActionState)
            if me.step_init == 0 then
                me:set_animation(15)
                me:set_status("using_action", true)
                attachment.attach(obj_attachment.kind, me, TOWER_ARM, "related", { anim = 0 })
                battle.play_sound(CAST_SOUND)
                s.timer = 0
                s.fired = false
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 24 then
                battle.play_sound(READY_SOUND)
            elseif not s.fired and s.timer >= 32 then
                s.fired = true
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                tower.spawn(me, me.panel_x + me.facing, me.panel_y, elem_num, damage, 6)
            elseif s.timer == 46 then
                me.related1 = nil
            end
            if s.timer >= 53 then
                me.related1 = nil
                me.attack_lockout = 120
                me:exit_attack()
            end
        end,
    }
end

return tower
