--!strict
-- BR4J 0808F6CC skips directional input in Real Operation. All three levels
-- fire course 0 after charging for 31 ticks.

local laser = require("./laser")
local navi_chips = require("../../lib/navi_chips")

local laserman = {}

type State = {
    -- The controller waiting for him (the flag it gave him, his +0x4C).
    controller: Object?,
    palette: number,
}

local SPRITE = asset.sprite("laserman")
local puff_sprite = asset.sprite("puff")
local navi_left = require("@exelib/navi_chips/left")
local SOUND_APPEAR = asset.sound("appear")
local SOUND_FIRE = asset.sound("laser")
-- The puff he goes in (effect row 0x13).
local PUFF = new.effect { sprite = puff_sprite, anim = 0, palette = 0, steps = 4 }
local SOLID = 0x10
-- His last animation (4) lasts 8 of his sprite's steps.
local LAST_STEPS = 8
local APPEAR, ATTACK = 0x0, 0x4

-- Action 0 (0x080CACB4): 21 ticks; then, on a solid panel, his attack; else he goes.
local function appear(me: Object)
    local left = me.timer - 1
    me.timer = int.u16(left)
    if left >= 0 then
        return
    end
    if field.check(me.panel_x, me.panel_y, SOLID, 0) then
        me:set_action(ATTACK)
    else
        me:set_lifecycle("destroy")
    end
end

local function attack(me: Object)
    if me.phase == 0 then
        if me.phase_init == 0 then
            me.phase_init = 1
            me.anim = 2
            me.timer = 30
        end
        local left = me.timer - 1
        me.timer = int.u16(left)
        if left >= 0 then
            return
        end
        me.anim = 3
        laser.spawn(me, me.panel_x + me.facing, me.panel_y, 0)
        me.timer = 80
        battle.play_sound(SOUND_FIRE)
        me.phase, me.phase_init = 4, 0
    elseif me.phase == 4 then
        local left = me.timer - 1
        me.timer = int.u16(left)
        if left < 0 then
            me.anim = 4
            me.phase, me.phase_init = 8, 0
        end
    elseif me.phase == 8 then
        if me.sprite.steps >= LAST_STEPS then
            me:set_lifecycle("destroy")
        end
    else
        error(string.format("LaserMan's attack's phase %#x reads past its table (0x080CACF0)", me.phase))
    end
end

-- 0x080CAC8A: his action; off the field, he goes.
local function tick(me: Object)
    if me.action == APPEAR then
        appear(me)
    elseif me.action == ATTACK then
        attack(me)
    else
        error(string.format("LaserMan's action %#x reads past his table (0x080CACAC)", me.action))
    end
    if not field.valid(me.panel_x, me.panel_y) then
        me:set_lifecycle("destroy")
    end
end

-- 0x080CAC28: his sprite (08-16) with his shadow, shown, in animation 0, his chip's palette, facing his side's way, on
-- his panel; his sound; 20 ticks; then his first tick.
local function init(me: Object)
    local s = me.state :: State
    local sprite = me.sprite
    sprite:load(SPRITE)
    sprite.shadow = "ground"
    me.visible = true
    me.anim, me.anim_loaded = 0, 0
    sprite:set_animation(0)
    sprite.palette = s.palette
    sprite:set_flip(me.alliance)
    me:set_coordinates_from_panel()
    battle.play_sound(SOUND_APPEAR)
    me.timer = 20
    me:set_lifecycle("update")
    tick(me)
end

laserman.kind = new.kind {
    id = "laserman/navi",
    pool = "actor",
    state = { controller = "object", palette = "u8" },
    -- 0x080CABE4: by his state, then his sprite, while dimmed too.
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            init(me)
        elseif l == "update" then
            tick(me)
        else
            -- 0x080CAC08: a puff 16 pixels above him; the controller moves on; he is freed.
            local p = me.pos
            battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), PUFF)
            local controller = (me.state :: State).controller
            if controller then
                navi_left(controller)
            end
            me:free()
            return
        end
        me:update_sprite_while_dimmed()
    end,
}

-- 0x080CAD98: LaserMan for the controller's user, with the damage plus the bonus, in the chip's palette. (His position
-- is the spawner's registers: the row, the element and 0.)
local function spawn(controller: Object, damage: number, chip: ChipSpec): Object?
    local o = battle.spawn(laserman.kind, Vec3.new(controller.panel_y, controller.element, 0))
    if not o then
        return nil
    end
    o.panel_x, o.panel_y = controller.panel_x, controller.panel_y
    o.element = controller.element
    o.alliance = controller.alliance
    o:set_damage_word(damage)
    local s = o.state :: State
    s.controller = controller
    s.palette = chip.palette
    return o
end

export type ChipSpec = { id: string, palette: number }

-- A LaserMan chip's controller: the short course (the user warps out, 11 ticks, LaserMan, 21 ticks after he left, the
-- user warps back in).
local function controller(chip: ChipSpec): NaviChipController
    return navi_chips.controller {
        id = chip.id,
        name = "LaserMan",
        spawn = function(c: Object, _user: Object, damage: number): Object?
            return spawn(c, damage, chip)
        end,
        short = navi_chips.SHORT,
    }
end

return { controller = controller }
