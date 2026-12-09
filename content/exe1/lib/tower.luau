--!strict
-- EXE1 Elemental Tower controller (`FireTowr`, `AquaTowr`, `WoodTowr`).
-- Spawns advancing tower pillars (`00-76`, `00-7b`, `00-7d`, anims `0->1->2`, `HFlip = side ^ 1`, `shadow = "with_sprite"`).

local attachment = require("@exelib/attachment")
local obj_attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local hitbox = require("./hitbox")
local sparks = require("./sparks")
local regions = require("@exelib/regions")

local tower = {}

export type Spec = {
    id: string,
    element: string,
    sprite: SpriteAsset,
    spark: Spark,
    sound: Sound,
}

type TowerState = {
    timer: number,
    damage: number,
    element: number,
    steps_left: number,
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
local FIRE_SOUND = asset.sound("fire-tower")
local AQUA_SOUND = asset.sound("aqua-tower")
local WOOD_SOUND = asset.sound("wood-tower")

local SPREAD_DELAY = 12
local HOLD_TICKS = 26

local function erupt_ticks(elem: number): number
    if elem == 1 then
        return 3 -- FireTowr a0: 3f
    elseif elem == 2 then
        return 14 -- AquaTowr a0
    else
        return 11 -- WoodTowr a0: 11f
    end
end

local tower_kind: Kind
tower_kind = new.kind {
    id = "tower-pillar",
    pool = "attack",
    state = { timer = "u16", damage = "u16", element = "u8", steps_left = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: TowerState
        if l == "destroy" then
            me:free()
            return
        end
        if l == "init" then
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0)
            me.visible = true
            local sp = if s.element == 1 then sparks.fire elseif s.element == 2 then sparks.aqua else sparks.wood
            local asset_sp = if s.element == 1 then FIRE_TOWER elseif s.element == 2 then AQUA_TOWER else WOOD_TOWER
            local sfx = if s.element == 1 then FIRE_SOUND elseif s.element == 2 then AQUA_SOUND else WOOD_SOUND
            me.sprite:load(asset_sp)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.sprite:set_animation(0)
            battle.play_sound(sfx)
            s.timer = 0
            me:set_lifecycle("update")
            hitbox.spawn(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = s.element,
                z = 0,
                region = regions.single,
                hit_effect = sp,
                target = collision.ally_and_obstacle,
                self_type = collision.attack,
                damage = s.damage,
                hit_mod = 2,
            })
            return
        end
        me.sprite:step()
        s.timer += 1
        if s.timer == erupt_ticks(s.element) then
            me.sprite:set_animation(1)
        elseif s.timer == HOLD_TICKS - 4 then
            me.sprite:set_animation(2)
        end
        if s.timer == SPREAD_DELAY and s.steps_left > 0 then
            local nx = me.panel_x + (if me.alliance == 0 then 1 else -1)
            if nx >= 1 and nx <= 6 and field.panel(nx, me.panel_y) ~= nil then
                local child = battle.spawn(tower_kind, Vec3.zero)
                if child then
                    child.alliance = me.alliance
                    child.flip = bit32.bxor(me.alliance, 1)
                    child.panel_x = nx
                    child.panel_y = me.panel_y
                    local cs = child.state :: TowerState
                    cs.damage = s.damage
                    cs.element = s.element
                    cs.steps_left = s.steps_left - 1
                end
            end
        end
        if s.timer >= HOLD_TICKS then
            me:set_lifecycle("destroy")
        end
    end,
}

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
            if not s.fired and s.timer >= 8 then
                s.fired = true
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local sx = me.panel_x + me.facing
                if sx >= 1 and sx <= 6 then
                    local o = battle.spawn(tower_kind, Vec3.zero)
                    if o then
                        o.alliance = me.alliance
                        o.flip = bit32.bxor(me.alliance, 1)
                        o.panel_x = sx
                        o.panel_y = me.panel_y
                        local os = o.state :: TowerState
                        os.damage = damage
                        os.element = elem_num
                        os.steps_left = 4
                    end
                end
            end
            if s.timer >= 24 then
                me.related1 = nil
                me.attack_lockout = 16
                me:exit_attack()
            end
        end,
    }
end

return tower
