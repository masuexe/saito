--!strict
-- EXE2 Geddon1..3 dimming controller (`AE2E` `DimChip18_Geddon` `0x080C4EC8` -> `Eff27` `0x080BD2E4`):
--   - Collects all solid panels (`flags & 0x10`) on the `6x3` field, shuffles them, and mutates 1 panel every `8` ticks.
--   - `Geddon1` (`0x0800854C`): cracks uncracked solid panels and breaks unoccupied cracked panels (`Eff00[0x02]` puff + `SFX 0x7B`).
--   - `Geddon2` (`0x08008618`): breaks unoccupied solid panels and cracks occupied uncracked panels (`Eff00[0x02]` puff + `SFX 0x7B`).
--   - `Geddon3` (`0x08008664`): converts all solid panels to Poison (`Eff15` rising purple bubble `14-01:a1 pal 1` + `SFX 0xB6`).
--   - Waits `30` ticks (`0x1E`, `0x080C4F5E`) after all panels finish before undimming.

local dimming_chips = require("@exelib/dimming")
local panels = require("@exelib/panels")
local quake = require("@exelib/geddon/quake")
local rising_bubble = require("../../objects/rising_bubble")

local SMALL_PUFF_SPRITE = asset.sprite("small-puff")

local quakes = quake.make {
    id = "support/geddon-quake",
    puff = new.effect { sprite = SMALL_PUFF_SPRITE, anim = 1, palette = 0, steps = 16 },
    bubble = rising_bubble.kind,
    sounds = {
        puff = asset.sound("panel-crack"), -- SFX 0x7B
        bubble = asset.sound("areagrab-blocked"), -- SFX 0xB6
        poison = asset.sound("areagrab-blocked"), -- SFX 0xB6
    },
}

local function geddon1_apply(x: number, y: number): boolean
    local p = field.panel(x, y)
    if not p or not field.solid(x, y) then
        return false
    end
    if p.kind == "cracked" then
        if field.check(x, y, panels.SOLID, panels.OCCUPIED) then
            field.set_type(x, y, "broken")
            return true
        end
        return false
    end
    field.set_type(x, y, "cracked")
    return true
end

local function geddon2_apply(x: number, y: number): boolean
    local p = field.panel(x, y)
    if not p or not field.solid(x, y) then
        return false
    end
    if field.check(x, y, panels.SOLID, panels.OCCUPIED) then
        field.set_type(x, y, "broken")
        return true
    end
    if p.kind ~= "cracked" then
        field.set_type(x, y, "cracked")
        return true
    end
    return false
end

local CRACK = quakes.change {
    apply = geddon1_apply,
    show = quakes.puff,
}

local BREAK = quakes.change {
    apply = geddon2_apply,
    show = quakes.puff,
}

local POISON = quakes.change {
    apply = function(x: number, y: number): boolean
        return field.overwrite(x, y, "poison")
    end,
    show = quakes.bubbles,
}

type State = { change: GeddonChange, busy: boolean }

local POST_WAIT = 30

local GEDDON_CTRL = new.kind {
    id = "support/geddon-controller",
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

local function hook(change: GeddonChange): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(GEDDON_CTRL, user, spec, true)
        if o then
            (o.state :: State).change = change
        end
        return o
    end
end

return {
    geddon1 = hook(CRACK),
    geddon2 = hook(BREAK),
    geddon3 = hook(POISON),
}
