--!strict
-- EXE1 Elemental Tower controller (`FireTowr`, `AquaTowr`, `WoodTowr`).
-- Spawns 3 advancing tower pillars (`00-75`, `00-8f`, `00-9a`, each with 3+ anims) down the user's lane.

local collision = require("../rules/collision")
local hitbox = require("./hitbox")
local sparks = require("./sparks")
local regions = require("@exelib/regions")
local anims = require("./anims")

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
    sprite: SpriteAsset?,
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

local SPREAD_DELAY = 8
local HOLD_TICKS = 16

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
            me.sprite:load(asset_sp)
            me.sprite:set_animation(0)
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
        if s.timer == SPREAD_DELAY and s.steps_left > 0 then
            local nx = me.panel_x + me.facing
            if nx >= 1 and nx <= 6 and field.panel(nx, me.panel_y) ~= nil then
                local child = battle.spawn(tower_kind, Vec3.zero)
                if child then
                    child.alliance = me.alliance
                    child.flip = me.flip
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
                me:set_animation(anims.buster_shoot(me))
                me:set_status("using_action", true)
                battle.play_sound(spec.sound)
                s.timer = 0
                s.fired = false
                me.step_init = 4
                return
            end
            s.timer += 1
            if not s.fired and s.timer >= 6 then
                s.fired = true
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local sx = me.panel_x + me.facing
                if sx >= 1 and sx <= 6 then
                    local o = battle.spawn(tower_kind, Vec3.zero)
                    if o then
                        o.alliance = me.alliance
                        o.flip = me.flip
                        o.panel_x = sx
                        o.panel_y = me.panel_y
                        local os = o.state :: TowerState
                        os.damage = damage
                        os.element = elem_num
                        os.steps_left = 4
                    end
                end
            end
            if s.timer >= 18 then
                me.attack_lockout = 16
                me:exit_attack()
            end
        end,
    }
end

return tower
