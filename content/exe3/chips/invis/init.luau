--!strict
-- EXE3 Invis (compat/chips.toml ID 0x0A0): non-dimming action turning user invisible for 360 ticks
-- (A6BE Family 17, 0x080B1FB6: b11=0x02, flash=0x168=360t, SFX 0x91, 10t action wait; clears Mole/Shadow via 0x080B5832).

local anims = require("../lib/anims")
local api = require("../rules/api")

local INVIS_SOUND = asset.sound("invisible")
-- A6BE 0x080B1FF4 -> Effect 0x00 table 0x080EDB88[0x13] = 0c-06 (`heal`), anim 0, pal 0 (8 frames x 2t = 16t).
local INVIS_FX = new.effect { sprite = asset.sprite("heal"), anim = 0, palette = 0, steps = 16 }

type InvisState = { timer: number }

local INVIS_ACTION = new.action {
    id = "invis/action",
    state = { timer = "i16" },
    update = function(me: Object, s: InvisState)
        if me.step == 0 then
            me:set_animation(anims.idle(me))
            -- A6BE 0x080B5832: Invis, Mole, and Shadow are mutually exclusive.
            me:set_status_timer("submerged", 0)
            me:set_status("submerged", false)
            api.set_shadow_ticks(me.alliance, 0)
            me:set_status_timer("flash", 360)
            me:set_status("invisible", true)
            battle.effect(me.pos, INVIS_FX, me.alliance)
            battle.play_sound(INVIS_SOUND)
            s.timer = 10
            me.step = 4
            return
        end
        s.timer -= 1
        if s.timer <= 0 then
            me:exit_attack()
        end
    end,
}

local chip: Chip = {
    action = INVIS_ACTION,
    codes = { "B", "E", "F", "R", "S", "*" },
    element = "null",
    family = "invisible",
    class = "standard",
    rarity = 2,
    mb = 11,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
    extra_flags = { "rush_cancels" },
    auto_battle = { class = "when_visible" },
}

return { invis = chip }
