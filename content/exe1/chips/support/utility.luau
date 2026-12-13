--!strict
-- Dim09_Repair (AREE 08098D58) and Dim0F_Invis (08099114) share a 60f hold.
local dimming = require("@exelib/dimming")
local REPAIR = asset.sound("steal-land")
local stealth = require("../../lib/stealth")
local iron = require("../../lib/iron_body")
local INTERRUPT = asset.sound("interrupt")
local BREAK = new.effect { id = "support/interrupt", sprite = asset.sprite("interrupt"), anim = 0, palette = 0, steps = 60 }

local function mend(side: number)
    -- RepairPanels uses the original 3x3 home area even after Steal.
    local first = 1 + side * 3
    for x = first, first + 2 do
        for y = 1, 3 do
            field.set_type(x, y, "normal")
        end
    end
    battle.play_sound(REPAIR)
end

local function controller(id: string, apply: (Object) -> (), hold: number?, blink_user: boolean?): (Object, DimmingChipSpec) -> Object?
    local kind = new.kind {
        id = "support/" .. id,
        pool = "effect",
        update = dimming.phases {
            name = id,
            effect = function(me: Object)
                local user = me.related1
                if me.phase_init == 0 then
                    if user and user.active and user.hp > 0 then
                        apply(user)
                    end
                    me.timer = hold or 60
                    me.phase_init = 4
                end
                if blink_user and user and user.active then
                    -- Dim0F_Invis (0x0809922C): blink user every other frame during the 60f dimmed hold.
                    user.visible = (me.timer % 2) == 1
                end
                me.timer -= 1
                if me.timer == 0 then
                    if blink_user and user and user.active then
                        user.visible = true
                    end
                    dimming.done(me)
                end
            end,
        },
    }
    return function(user: Object, spec: DimmingChipSpec): Object?
        return dimming.spawn(kind, user, spec, true)
    end
end

local function invis(id: string, ticks: number): (Object, DimmingChipSpec) -> Object?
    return controller(id, function(user: Object)
        stealth.invis(user, ticks)
    end, 60, true)
end

-- Dim1C invalidates the opponent's remaining picks. A running attack
-- has already been copied out of the hand and is allowed to finish.
local function interrupt(user: Object)
    local side = 1 - user.alliance
    local target = battle.player(side)
    if not target or not target.active then
        return
    end
    for i = battle.hand_cursor(side), 9 do
        if battle.hand_entry(side, i, "chip") then
            battle.set_hand_entry(side, i, "chip", nil)
            battle.set_hand_entry(side, i, "damage", 0)
            battle.set_hand_entry(side, i, "attack_bonus", 0)
            battle.set_hand_entry(side, i, "charge_bonus", 0)
        end
    end
    target.chips_held = 0
    target:set_request("chip", false)
    battle.set_hud("chip_window", false, side)
    local pos = Vec3.new(target.pos.x, target.pos.y, target.pos.z + 0x11_0000)
    local fx = battle.effect(pos, BREAK, 0)
    if fx then
        fx.run_while_dimmed = true
    end
    battle.play_sound(INTERRUPT)
end

return {
    interupt = controller("interupt", interrupt, 90),
    ironbody = controller("ironbody", iron.apply),
    dropdown = controller("dropdown", stealth.dropdown, 60, true),
    popup = controller("popup", stealth.popup, 60, true),
    repair = controller("repair", function(user: Object)
        mend(user.alliance)
    end),
    invis1 = invis("invis1", 360),
    invis2 = invis("invis2", 480),
    invis3 = invis("invis3", 600),
}
