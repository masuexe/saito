--!strict
local dimming = require("@exelib/dimming")
local effects = require("../../lib/effects")
local strike = require("../../lib/strike")
local sparks = require("../../lib/sparks")
local CRACK = asset.sound("panel-crack")

-- Act00_Chip11. At the top or bottom row, only the two on-field
-- panels are in range. A panel with a body on it stays intact.
local function panel_out(id: string, radius: number): ChipSpec
    return {
        codes = { "B", "D", "G", "L", "S" }, element = "null", family = "null",
        class = "standard", rarity = 1 + radius, damage = 0, flags = {},
        action = new.action {
            id = id,
            state = { t = "u8" },
            update = function(me: Object, s: { t: number })
                if me.step_init == 0 then
                    me:set_status("using_action", true)
                    me:set_animation(1)
                    s.t = 0
                    me.step_init = 4
                    return
                end
                s.t += 1
                if s.t == 20 then
                    local x = me.panel_x + me.facing
                    for y = me.panel_y - radius, me.panel_y + radius do
                        if not field.valid(x, y) then
                            continue
                        end
                        if strike.occupied(x, y) then
                            strike.panel(me, x, y, 10, 0, 0, nil, sparks.sword)
                        elseif field.break_empty(x, y) then
                            strike.effect(x, y, effects.trap_mark, me.alliance)
                        end
                    end
                    battle.play_sound(CRACK)
                    me:exit_attack()
                end
            end,
        },
    }
end

-- Dim12. Lay out the sweep relative to the user, once per eligible
-- panel. A previously cracked panel stays cracked under Geddon1.
local function geddon(id: string, destroy: boolean): (Object, DimmingChipSpec) -> Object?
    local interval = if destroy then 8 else 6
    local kind = new.kind {
        id = "support/" .. id,
        pool = "effect",
        state = { cursor = "u8" },
        update = dimming.phases {
            name = id,
            effect = function(me: Object)
                if me.phase_init == 0 then
                    me.timer = 48
                    me.phase_init = 4
                end
                if me.timer > 0 then
                    me.timer -= 1
                    return
                end
                local s = me.state :: { cursor: number }
                while s.cursor < 18 do
                    local column = s.cursor % 6 + 1
                    local x = if me.alliance == 0 then column else 7 - column
                    local y = s.cursor // 6 + 1
                    s.cursor += 1
                    if not field.solid(x, y) then
                        continue
                    end
                    if destroy then
                        if strike.occupied(x, y) or not field.break_empty(x, y) then
                            continue
                        end
                    elseif bit32.btest(field.flags(x, y), 0x40) or not field.crack(x, y) then
                        continue
                    end
                    strike.effect(x, y, effects.trap_mark, me.alliance)
                    battle.play_sound(CRACK)
                    me.timer = interval - 1
                    return
                end
                dimming.done(me)
            end,
        },
    }
    return function(user: Object, spec: DimmingChipSpec): Object?
        return dimming.spawn(kind, user, spec, true)
    end
end

return {
    single = panel_out("x-panel1", 0),
    wide = panel_out("x-panel3", 1),
    crack = geddon("geddon1", false),
    break_all = geddon("geddon2", true),
}
