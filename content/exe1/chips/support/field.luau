--!strict
local attachment = require("@exelib/attachment")
local dimming = require("@exelib/dimming")
local panels = require("@exelib/panels")
local obj_attachment = require("../../objects/attachment")
local effects = require("../../lib/effects")
local strike = require("../../lib/strike")
local sparks = require("../../lib/sparks")
local ARM = attachment.look { sprite = asset.sprite("wave-arm"), palette = 0 }
local CRACK = asset.sound("panel-crack")

local function puff_dimmed(x: number, y: number, side: number)
    local cx, cy = field.center(x, y)
    local fx = battle.effect(Vec3.new(cx, cy, 0), effects.trap_mark, side)
    if fx then
        fx.run_while_dimmed = true
    end
end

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
                    me:set_animation(12)
                    attachment.attach(obj_attachment.kind, me, ARM, "related", { anim = 0 })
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
                            strike.panel(me, x, y, 10, 0, 2, nil, sparks.sword)
                        elseif field.break_empty(x, y) then
                            strike.effect(x, y, effects.trap_mark, me.alliance)
                        end
                    end
                    battle.play_sound(CRACK)
                elseif s.t == 32 then
                    me:set_animation(13)
                    local hand = me.related1
                    if hand and hand.active then
                        hand:set_animation(1)
                    end
                elseif s.t == 37 then
                    me.related1 = nil
                    me:exit_attack()
                end
            end,
        },
    }
end

-- Dim12. Picks a random eligible panel every 6f (Geddon1) / 8f (Geddon2)
-- after the 48f intro hold and spawns Fx00[43] + SFX 123 while dimmed.
local function geddon(id: string, destroy: boolean): (Object, DimmingChipSpec) -> Object?
    local interval = if destroy then 8 else 6
    local kind = new.kind {
        id = "support/" .. id,
        pool = "effect",
        update = dimming.phases {
            name = id,
            effect = function(me: Object)
                if me.phase_init == 0 then
                    me.timer = 48 + 6
                    me.phase_init = 4
                end
                me.timer -= 1
                if me.timer > 0 then
                    return
                end
                local cands: { { x: number, y: number } } = {}
                for y = 1, 3 do
                    for x = 1, 6 do
                        if not field.solid(x, y) then
                            continue
                        end
                        if destroy then
                            if not bit32.btest(field.flags(x, y), panels.OCCUPIED) then
                                table.insert(cands, { x = x, y = y })
                            end
                        elseif not bit32.btest(field.flags(x, y), 0x40) then
                            table.insert(cands, { x = x, y = y })
                        end
                    end
                end
                if #cands == 0 then
                    dimming.done(me)
                    return
                end
                local pick = cands[1 + battle.rng_positive() % #cands]
                if destroy then
                    field.break_empty(pick.x, pick.y)
                else
                    field.crack(pick.x, pick.y)
                end
                puff_dimmed(pick.x, pick.y, me.alliance)
                battle.play_sound(CRACK)
                me.timer = interval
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
