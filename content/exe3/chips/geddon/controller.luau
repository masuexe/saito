--!strict
-- EXE3 Geddon1-3 dimming controller (ROM Dimming 25, A6BE 0x080FA2E0 -> EffObj 0x12 0x080EF0F8):
--   - Spawns field-wide shuffled 8-tick/panel changer (`@exelib/geddon/quake`).
--   - Geddon1/2 play `0x7B` (`panel-crack`) + `14-02` anim 1 (16t); Geddon3 plays `0xB6` (`arrive`) once + purple rising bubble (`0x080EF19E..0x080EF1A6`).
--   - Waits 30 ticks (`0x1E`, `0x080FA376`) after all panels finish before undimming!

local dimming_chips = require("@exelib/dimming")
local quake = require("@exelib/geddon/quake")
local rising_bubble = require("../../objects/rising_bubble")
local small_puff_sprite = asset.sprite("small-puff")

local quakes = quake.make {
    id = "geddon/quake",
    puff = new.effect { sprite = small_puff_sprite, anim = 1, palette = 0, steps = 16 },
    bubble = rising_bubble.kind,
    sounds = {
        puff = asset.sound("panel-crack"),
        bubble = asset.sound("arrive"),
        poison = asset.sound("arrive"),
    },
}

type Change = GeddonChange
type State = { change: Change, busy: boolean }

local POST_WAIT = 30

local kind = new.kind {
    id = "geddon/controller",
    pool = "effect",
    state = { change = "record:geddon-change", busy = "bool" },
    update = dimming_chips.phases {
        name = "Geddon",
        effect = function(me: Object)
            local s = me.state :: State
            if me.phase_init == 0 then
                s.busy = true
                quakes.spawn(me, s.change, me)
                me.phase_init = 4
                return
            elseif me.phase_init == 4 then
                if not s.busy then
                    me.timer = POST_WAIT
                    me.phase_init = 8
                end
                return
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function hook(change: Change): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(kind, user, spec, true)
        if o then
            (o.state :: State).change = change
        end
        return o
    end
end

return { kind = kind, hook = hook, quake = quakes }
