--!strict
-- EXE3 Tango NaviCust support actor (A6BE Pool 1 0x21 = 0x080BF390, sprite 0c-26).

local heal = require("./heal")

local TANGO_SPRITE = asset.sprite("tango") -- 0c-26
local THROW_SOUND = asset.sound("minibomb-throw") -- 0x77

local BACK_X = 0x11_0000 -- 17px behind own navi (0xFFEF_0000 * facing)
local START_Z = 0x0104_0000 -- 260px
local DROP_Z = 0x4_0000 -- 4px/t for 40t -> 100px
local RISE_Z = 0x10_0000 -- 16px/t for 10t
local HEAL_FRONT_X = 0x10_0000 -- +16px forward
local HEAL_OFFSET_Z = 0x28_0000 -- -40px

local LAND_STEPS = 10
local THROW_STEPS = 10
local BOW_STEPS = 4

export type State = { healing: boolean }

local function facing_dir(me: Object): number
    return 1 - 2 * me.alliance
end

local function next_phase(me: Object, phase: number)
    me.phase, me.phase_init = phase, 0
end

local function tick(me: Object)
    local p = me.phase
    local s = me.state :: State
    if p == 0 then
        local at = me.pos
        me.pos = Vec3.new(at.x, at.y, int.i32(at.z - DROP_Z))
        me.timer -= 1
        if me.timer == 0 then
            me.anim = 1
            next_phase(me, 4)
        end
    elseif p == 4 then
        if me.sprite.steps < LAND_STEPS then
            return
        end
        me.timer = 30
        next_phase(me, 8)
    elseif p == 8 then
        me.timer -= 1
        if me.timer == 0 then
            me.anim = 2
            next_phase(me, 0xC)
        end
    elseif p == 0xC then
        if me.sprite.steps < THROW_STEPS then
            return
        end
        local navi = battle.player(me.alliance)
        if navi then
            local at = me.pos
            local from = Vec3.new(
                int.i32(at.x + facing_dir(me) * HEAL_FRONT_X),
                at.y,
                int.i32(at.z - HEAL_OFFSET_Z)
            )
            heal.spawn(me, from, navi.panel_x, navi.panel_y)
        end
        battle.play_sound(THROW_SOUND)
        me.timer = 40
        next_phase(me, 0x10)
    elseif p == 0x10 then
        if s.healing then
            return
        end
        me.timer -= 1
        if me.timer == 0 then
            me.anim = 3
            next_phase(me, 0x14)
        end
    elseif p == 0x14 then
        if me.sprite.steps < BOW_STEPS then
            return
        end
        me.anim = 4
        me.timer = 57
        next_phase(me, 0x18)
    elseif p == 0x18 then
        me.timer -= 1
        if me.timer == 0 then
            me.timer = 10
            next_phase(me, 0x1C)
        end
    elseif p == 0x1C then
        local at = me.pos
        me.pos = Vec3.new(at.x, at.y, int.i32(at.z + RISE_Z))
        me.timer -= 1
        if me.timer == 0 then
            me:set_lifecycle("destroy")
        end
    else
        error(string.format("EXE3 Tango phase %#x out of range", p))
    end
end

local function init(me: Object)
    local sprite = me.sprite
    sprite:load(TANGO_SPRITE)
    sprite.shadow = "with_sprite"
    me.anim, me.anim_loaded = 0, 0
    sprite:set_animation(0)
    sprite:set_flip(bit32.bxor(me.alliance, me.flip))
    me.visible = true
    local navi = battle.player(me.alliance)
    if not navi then
        me:set_lifecycle("destroy")
        return
    end
    me.panel_x, me.panel_y = navi.panel_x, navi.panel_y
    local np = navi.pos
    me.pos = Vec3.new(int.i32(np.x - facing_dir(me) * BACK_X), np.y, START_Z)
    me.timer = 40
    me:set_lifecycle("update")
    tick(me)
end

local kind = new.kind {
    id = "tango",
    pool = "actor",
    state = { healing = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            init(me)
        elseif l == "update" then
            tick(me)
        else
            local controller = me.related1 :: Object
            local c = controller.state :: { out: boolean }
            c.out = false
            me:free()
        end
        me:update_sprite()
    end,
}

local function spawn(controller: Object, _eaten: Chip?): Object?
    local o = battle.spawn(kind, Vec3.zero)
    if not o then
        return nil
    end
    o.alliance = controller.alliance
    o.related1 = controller
    local c = controller.state :: { out: boolean }
    c.out = true
    o.run_while_dimmed = true
    return o
end

return { kind = kind, spawn = spawn, warps = false } :: SupportActor
