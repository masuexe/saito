--!strict
-- Shared PanlGrab & AreaGrab dimming controller & falling GrabShot (EXE2/EXE3 AreaLock semantics).

local dimming_chips = require("@exelib/dimming")
local panels = require("@exelib/panels")
local regions = require("@exelib/regions")

local grab = {}

export type Config = {
    shot_id: string,
    controller_id: string,
    sprite: SpriteAsset,
    fall_sound: Sound,
    land_sound: Sound,
    hit_effect: Spark,
    target: CollisionType,
    self_type: CollisionType,
}

local START_Z, FALL_SPEED = 0x100_0000, 0x8_0000
local STOLEN_TICKS = 0x708
local FALL_STEPS, LAND_STEPS = 8, 20
local WAIT = 0x3C

local ALLIANCE_1, OCCUPIED = 0x20, panels.OCCUPIED
local TAKES = {
    [0] = { require = ALLIANCE_1, forbid = OCCUPIED },
    [1] = { require = 0, forbid = bit32.bor(OCCUPIED, ALLIANCE_1) },
}

type ShotState = { silent: boolean }
type CtrlState = { bonus: number, whole_column: boolean }

local function find_area_column(side: number): number?
    local start_x = if side == 0 then 1 else 6
    local step_x = if side == 0 then 1 else -1
    local x = start_x
    for _ = 1, 6 do
        for y = 1, 3 do
            local p = field.panel(x, y)
            if p and p.alliance ~= side then
                return x
            end
        end
        x += step_x
    end
    return nil
end

local function find_row_panel(side: number, y: number): (number?, number?)
    local start_x = if side == 0 then 1 else 6
    local step_x = if side == 0 then 1 else -1
    local x = start_x
    for _ = 1, 6 do
        local p = field.panel(x, y)
        if p and p.alliance ~= side then
            return x, y
        end
        x += step_x
    end
    return nil, nil
end

function grab.make(cfg: Config)
    local function tick_shot(me: Object)
        local s = me.state :: ShotState
        local a = me.action
        if a == 0 then
            local p = me.pos
            local z = int.i32(p.z - me.vel.z)
            me.pos = Vec3.new(p.x, p.y, z)
            if z > 0 then
                return
            end
            me.pos = Vec3.new(p.x, p.y, 0)
            if not s.silent then
                battle.play_sound(cfg.land_sound)
            end
            local x, y = me.panel_x, me.panel_y
            local hit = battle.hitbox(me, {
                panel_x = x,
                panel_y = y,
                element = me.element,
                z = 0,
                region = regions.single,
                hit_effect = cfg.hit_effect,
                target = cfg.target,
                self_type = cfg.self_type,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 1,
            })
            if hit then
                hit.run_while_dimmed = true
            end
            local takes = TAKES[me.alliance]
            local pnl = field.panel(x, y)
            if pnl and pnl.kind ~= "missing" and field.check(x, y, takes.require, takes.forbid) then
                field.set_alliance(x, y, me.alliance)
                field.set_column_timer(x, STOLEN_TICKS)
            end
            me.action = 4
        elseif a == 4 then
            me.anim = 1
            me.action = 8
        else
            local done = if me.sprite.animation == 1
                then me.sprite.steps >= LAND_STEPS
                else (me.sprite.steps > 0 and me.sprite.steps % FALL_STEPS == 0)
            if done then
                me.lifecycle = "destroy"
            end
        end
        me:update_sprite()
    end

    local shot_kind = new.kind {
        id = cfg.shot_id,
        pool = "attack",
        state = { silent = "bool" },
        update = function(me: Object)
            local l = me.lifecycle
            if l == "init" then
                me.visible = true
                local sprite = me.sprite
                sprite:load(cfg.sprite)
                sprite.shadow = "with_sprite"
                me.anim, me.anim_loaded = 0, 0xFF
                me.vel = Vec3.new(me.vel.x, me.vel.y, FALL_SPEED)
                local cx, cy = field.center(me.panel_x, me.panel_y)
                me.pos = Vec3.new(cx, cy, START_Z)
                if not (me.state :: ShotState).silent then
                    battle.play_sound(cfg.fall_sound)
                end
                me.lifecycle = "update"
                tick_shot(me)
            elseif l == "update" then
                tick_shot(me)
            else
                me:destroy()
                return
            end
            me:update_sprite_while_dimmed()
        end,
    }

    local ctrl_kind = new.kind {
        id = cfg.controller_id,
        pool = "effect",
        state = { bonus = "u16", whole_column = "bool" },
        update = dimming_chips.phases {
            name = "AreaGrab",
            effect = function(me: Object)
                local s = me.state :: CtrlState
                if me.phase_init == 0 then
                    local damage = int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16)) + s.bonus)
                    local function drop(x: number, y: number, silent: boolean)
                        local o = battle.spawn(shot_kind, Vec3.zero)
                        if o then
                            o.panel_x, o.panel_y = x, y
                            o.element = me.element
                            o.alliance = me.alliance
                            o:set_damage_word(damage)
                            o.run_while_dimmed = true
                            ;(o.state :: ShotState).silent = silent
                        end
                    end
                    if s.whole_column then
                        local x = find_area_column(me.alliance)
                        if x then
                            for y = 1, 3 do
                                drop(x, y, y > 1)
                            end
                        end
                    else
                        local user = me.related1
                        local row_y = if user then user.panel_y else me.panel_y
                        local x, y = find_row_panel(me.alliance, row_y)
                        if x and y then
                            drop(x, y, false)
                        end
                    end
                    me.timer = WAIT
                    me.phase_init = 4
                end
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t < 0 then
                    dimming_chips.done(me)
                end
            end,
        },
    }

    local function hook(whole_column: boolean): (user: Object, spec: DimmingChipSpec) -> Object?
        return function(user: Object, spec: DimmingChipSpec): Object?
            local o = dimming_chips.spawn(ctrl_kind, user, spec)
            if o then
                local s = o.state :: CtrlState
                s.bonus = spec.bonus
                s.whole_column = whole_column
            end
            return o
        end
    end

    return {
        kind = ctrl_kind,
        shot = shot_kind,
        area = hook(true),
        panel = hook(false),
    }
end

return grab
