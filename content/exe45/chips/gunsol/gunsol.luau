--!strict
-- BR4J 080B731C: Real Operation skips the held-A check. The light drains
-- 2 HP per tick (4 in sunlight) and fills holes until the timer expires.

local attachment = require("../../objects/attachment")
local collision = require("../../rules/collision")
local common = require("@exelib/gundels/beam")
local gun_del_sol_sprite = asset.sprite("gun-del-sol")

local gunsol = {}

-- The sun beam (effect object #0x48, 0x080E7134: EXE5's, its hum 0x160).
local BEAM = common.make_kind("gunsol/beam", asset.sound("sun-beam"))

-- A chip's GunSol: its key; its gun (attachment rows 0x1F to 0x22: 0c-3b in palettes 0, 3, 6, 9); how long it fires
-- at most (0x080B7318); its beam in the shade and in the sun (0x080EDEEC's looks: 0x080E7130's sprite and a palette);
-- its hits' region (0x080EDFD4's, 0x080EDFD8's); the columns whose holes it fills, from the one it hits.
export type Spec = {
    id: string,
    gun: AttachmentLook,
    firing_ticks: number,
    beam: SunBeamLook,
    beam_in_sun: SunBeamLook,
    region: Region,
    columns: number,
}

type State = {
    -- Ticks left in the phase (AIAttackVars +0x10), and the beam (+0x1C).
    timer: number,
    beam: Object?,
}

local ANIM = 13
local SOUND = asset.sound("gundels1")
local WIND_UP_TICKS, RECOVER_TICKS = 6, 10
-- The beam, 80 pixels ahead of the navi.
local BEAM_AHEAD = 0x50
-- The hits: element 5, two panels ahead, 2 damage (4 in the sun).
local ELEMENT, AHEAD = 5, 2
local DAMAGE, SUN_DAMAGE = 2, 4
-- What the light fills, and what it leaves.
local HOLE: PanelType, NORMAL: PanelType = "hole", "normal"

local WIND_UP, FIRING, RECOVER = 0x0, 0x4, 0x8

-- 0x080EDF68: the holes in column x, its three rows, turned normal.
local function fill(x: number, y: number)
    for row = y - 1, y + 1 do
        local p = field.panel(x, row)
        if p and p.kind == HOLE then
            field.set_type(x, row, NORMAL)
        end
    end
end

function gunsol.action(spec: Spec): Action
    -- 0x080EDE44: the gun out with its sound; 6 ticks later its animation one on, the beam lit, firing.
    local function wind_up(me: Object, s: State)
        if me.step_init == 0 then
            me:set_status("using_action", true)
            me.anim, me.anim_loaded = ANIM, 0xFF
            me:open_counter_window()
            attachment.attach(me, spec.gun, "related", 3 * attachment.navi_index(me))
            battle.play_sound(SOUND)
            s.timer = WIND_UP_TICKS
            me.step_init = 4
            return
        end
        local t = s.timer - 1
        s.timer = int.u16(t)
        if t > 0 then
            return
        end
        s.timer = spec.firing_ticks
        local gun = me.related1
        if gun then
            gun.anim += 1
        end
        local look = if battle.navi(me.alliance).sun then spec.beam_in_sun else spec.beam
        s.beam = common.spawn(BEAM, me, look, Vec3.px(me.facing * BEAM_AHEAD, 0, 0), "related", false, true)
        me.step, me.step_init = FIRING, 0
    end

    local function fire(me: Object, s: State)
        local t = s.timer - 1
        s.timer = int.u16(t)
        if t < 0 then
            local b = s.beam
            if b then
                common.stop(b)
            end
            me.step, me.step_init = RECOVER, 0
            return
        end
        local x, y = me.panel_x + AHEAD * me.facing, me.panel_y
        battle.hitbox(me, {
            panel_x = x,
            panel_y = y,
            element = ELEMENT,
            z = 0,
            region = spec.region,
            hit_effect = nil,
            target = collision.hits_navis,
            self_type = collision.thrown_piercing_break,
            damage = if battle.navi(me.alliance).sun then SUN_DAMAGE else DAMAGE,
            hit_mod = 0,
        })
        for c = 0, spec.columns - 1 do
            fill(x + c * me.facing, y)
        end
    end

    -- 0x080EDFDC: the gun's animation one on; 11 ticks later, back to idle without it.
    local function recover(me: Object, s: State)
        if me.step_init == 0 then
            local gun = me.related1
            if gun then
                gun.anim += 1
            end
            s.timer = RECOVER_TICKS
            me.step_init = 4
        end
        local t = s.timer - 1
        s.timer = int.u16(t)
        if t >= 0 then
            return
        end
        me:set_status("using_action", false)
        me.anim = 0
        me.related1 = nil
        me:exit_attack()
    end

    return new.action {
        id = spec.id,
        state = { timer = "u16", beam = "object" },
        -- 0x080EDE0E: the phase, then the reactive-defense abort (requests 0x200, 0x400).
        update = function(me: Object, s: State)
            local step = me.step
            if step == WIND_UP then
                wind_up(me, s)
            elseif step == FIRING then
                fire(me, s)
            elseif step == RECOVER then
                recover(me, s)
            else
                error(string.format("GunSol's phase %#x reads past its table (0x080EDE38)", step))
            end
            if me:request("anti_damage_triggered") or me:request("anti_sword_triggered") then
                me:check_reactive_abort()
            end
        end,
    }
end

-- A gun in its palette (attachment rows 0x1F to 0x22).
function gunsol.gun(palette: number): AttachmentLook
    return attachment.look { sprite = gun_del_sol_sprite, palette = palette }
end

return gunsol
