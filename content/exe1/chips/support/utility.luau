--!strict
-- Dim09_Repair (AREE 08098D58) and Dim0F_Invis (08099114) share a 60f hold.
local dimming = require("@exelib/dimming")
local REPAIR = asset.sound("steal-land")
local INVIS = asset.sound("invisible")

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

local function controller(id: string, apply: (Object) -> ()): (Object, DimmingChipSpec) -> Object?
    local kind = new.kind {
        id = "support/" .. id,
        pool = "effect",
        update = dimming.phases {
            name = id,
            effect = function(me: Object)
                if me.phase_init == 0 then
                    local user = me.related1
                    if user and user.active and user.hp > 0 then
                        apply(user)
                    end
                    me.timer = 60
                    me.phase_init = 4
                end
                me.timer -= 1
                if me.timer == 0 then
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
        user:set_status_timer("flash", ticks)
        user:set_status("invisible", true)
        battle.play_sound(INVIS)
    end)
end

return {
    repair = controller("repair", function(user: Object)
        mend(user.alliance)
    end),
    invis1 = invis("invis1", 360),
    invis2 = invis("invis2", 480),
    invis3 = invis("invis3", 600),
}
