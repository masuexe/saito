--!strict
-- EXE3 Rush NaviCust support actor (A6BE Pool 1 0x1F = 0x080BEEE0, sprite 0c-25).

local collision = require("../../rules/collision")
local regions = require("@exelib/regions")
local statuses = require("../../rules/status")

local RUSH_SPRITE = asset.sprite("rush") -- 0c-25
local APPEAR_SOUND = asset.sound("fade") -- 0x93
local BITE_SOUND = asset.sound("crsshld-bite") -- 0x111
local DUST = new.effect { sprite = asset.sprite("immobilized"), anim = 2, palette = 0, steps = 4 } -- SimpleFx[0x04]

-- Exact A6BE `0c-25` animation lengths & dig SFX cadence.
local APPEAR_STEPS, BITE_STEPS, DIG_STEPS = 34, 22, 8

-- A6BE `0x080BF11C`: panel conditions for placing Rush on his own navi's panel.
local STAND: RushStand = {
    [0] = { require = 0x0001_0000, forbid = 0x0000_0001 },
    [1] = { require = 0x0001_0020, forbid = 0x0020_0001 },
}

local function mirrored(c: { require: number, forbid: number }): { require: number, forbid: number }
    return {
        require = bit32.bor(bit32.band(c.require, bit32.bnot(0x20)), bit32.band(c.forbid, 0x20)),
        forbid = bit32.bor(bit32.band(c.forbid, bit32.bnot(0x20)), bit32.band(c.require, 0x20)),
    }
end

local function place(me: Object)
    local navi = battle.player(me.alliance)
    local cond = if field.side_sign(me.alliance) > 0
        then STAND[me.alliance]
        else mirrored(STAND[field.canonical_side()])
    local x, y = me.alliance * 5 + 1, 2
    if navi and field.check(navi.panel_x, navi.panel_y, cond.require, cond.forbid) then
        x, y = navi.panel_x, navi.panel_y
    end
    me.panel_x, me.panel_y = x, y
    me:set_coordinates_from_panel()
    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
end

local function dust(at: Vec3)
    local fx = battle.effect(at, DUST)
    if fx then
        fx.run_while_dimmed = true
    end
end

local function enemy_direction(me: Object): number
    return 1 - 2 * me.alliance
end

local function appear(me: Object)
    if me.phase == 0 then
        if me.sprite.steps >= APPEAR_STEPS then
            me.anim = 1
            me.timer = 0x3C
            me.phase, me.phase_init = 4, 0
        end
    elseif me.phase == 4 then
        me.timer -= 1
        if me.timer == 0 then
            me:set_action(4)
        end
    else
        error(string.format("EXE3 Rush appear phase %#x out of range", me.phase))
    end
end

local function bite(me: Object)
    local p = me.phase
    if p == 0 then
        me.visible = false
        dust(me.pos)
        me.timer = 3
        me.phase, me.phase_init = 4, 0
    elseif p == 4 then
        me.timer -= 1
        if me.timer ~= 0 then
            return
        end
        local target = battle.player(bit32.bxor(me.alliance, 1))
        if not target then
            me:set_lifecycle("destroy")
            return
        end
        me.panel_x, me.panel_y = target.panel_x, target.panel_y
        me.collision.panel_x, me.collision.panel_y = target.panel_x, target.panel_y
        me:set_coordinates_from_panel()
        me.timer = 3
        me.phase, me.phase_init = 8, 0
    elseif p == 8 then
        me.timer -= 1
        if me.timer ~= 0 then
            return
        end
        me.visible = true
        me.anim = 2
        me.phase, me.phase_init = 0xC, 0
    elseif p == 0xC then
        if me.sprite.steps < BITE_STEPS then
            return
        end
        local target = battle.player(bit32.bxor(me.alliance, 1))
        if target then
            battle.advance_hand(target.alliance)
        end
        me.anim = 3
        me.timer = 0x3C
        me.collision:set_region(regions.single)
        me.phase, me.phase_init = 0x10, 0
    elseif p == 0x10 then
        if me.sprite.steps > 0 and me.sprite.steps % DIG_STEPS == 0 then
            battle.play_sound(BITE_SOUND)
        end
        me.collision:set_region(nil)
        me.timer -= 1
        if me.timer ~= 0 then
            return
        end
        local at = me.pos
        dust(Vec3.new(at.x - enemy_direction(me) * 0x8_0000, at.y, 0x20_0000))
        me:set_lifecycle("destroy")
    else
        error(string.format("EXE3 Rush bite phase %#x out of range", p))
    end
end

local function tick(me: Object)
    me.collision:remove()
    local a = me.action
    if a == 0 then
        appear(me)
    elseif a == 4 then
        bite(me)
    else
        error(string.format("EXE3 Rush action %#x out of range", a))
    end
    me.collision:present()
end

local function init(me: Object)
    local sprite = me.sprite
    sprite:load(RUSH_SPRITE)
    sprite.shadow = "with_sprite"
    me.anim, me.anim_loaded = 0, 0
    sprite:set_animation(0)
    sprite:set_flip(bit32.bxor(me.alliance, me.flip))
    me.visible = true
    place(me)
    battle.play_sound(APPEAR_SOUND)
    me.element = 0
    me.damage, me.stamina = 0, 0
    if not me:create_collision() then
        me:free()
        return
    end
    me:setup_collision(collision.rush_bite, collision.hits_navis, 0)
    me.collision.status_base = statuses.paralyze_190
    me.collision:set_region(nil)
    me:set_lifecycle("update")
    tick(me)
end

local function leave(me: Object)
    me.collision:free()
    local controller = me.related1
    if controller then
        local c = controller.state :: { out: boolean }
        c.out = false
    end
    me:free()
end

local kind = new.kind {
    id = "rush",
    pool = "actor",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            init(me)
        elseif l == "update" then
            tick(me)
        else
            leave(me)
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
