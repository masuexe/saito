--!strict
-- EXE3 Stage & Panel Control chips: HolyPanl, LavaStge, IceStage, GrassStg, SandStge, MetlStge, Snctuary.

local dimming_chips = require("@exelib/dimming")
local panel_changer = require("@exelib/panel_changer")
local panel_chips = require("@exelib/panel_chips/controller")

local CHANGER = panel_changer.make_kind("stage/panel-changer")

-- A6BE Dimming 4 (`0x080F8E48..0x080F8F24`) -> EffectObj 0x07 (`0x080EE34C`):
--   Spawns 64-tick flickering panel changer (`side_only = true`), waits for it to finish (`s.busy == false`),
--   then holds 30 ticks (`0x080F8EFC: mov r0, #0x1E`) before undimming.
type StageCtrlState = { change: PanelChange, busy: boolean }

local STAGE_CTRL = new.kind {
    id = "stage/controller",
    pool = "effect",
    state = { change = "record:panel-change", busy = "bool" },
    update = dimming_chips.phases {
        name = "PanelChange",
        effect = function(me: Object)
            local s = me.state :: StageCtrlState
            if me.phase_init == 0 then
                local user = me.related1 or battle.player(me.alliance)
                local spawner = user or me
                s.busy = true
                if not panel_changer.spawn(CHANGER, spawner, spawner.panel_x, spawner.panel_y, s.change, me) then
                    s.busy = false
                end
                me.phase_init = 4
            elseif me.phase_init == 4 then
                if s.busy then
                    return
                end
                me.timer = 30
                me.phase_init = 8
            else
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t <= 0 then
                    dimming_chips.done(me)
                end
            end
        end,
    },
}

local function stage_hook(change: PanelChange): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(STAGE_CTRL, user, spec, true)
        if o then
            local st = o.state :: StageCtrlState
            st.change = change
        end
        return o
    end
end

local SOUND = asset.sound("panel-poison") -- A6BE 0x10F finish
local TICK_SOUND = asset.sound("crack-start") -- A6BE 0x10E tick

local function stage_change(panel: PanelType, sides: { [number]: PanelCondition }, scope: "all" | "front"): PanelChange
    return panel_changer.change {
        panels = scope,
        panel = panel,
        ticks = 64, -- A6BE EffectObj 0x07 = 64t flicker
        flicker = true,
        sides = sides,
        tick_sound = TICK_SOUND,
        change_sound = SOUND,
    }
end

local holypanl: Chip = {
    codes = { "E", "J", "L", "R", "U", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 14,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = stage_hook(stage_change("holy", panel_chips.ANY, "front")),
}

local lavastge: Chip = {
    codes = { "A", "E", "R", "T", "Y", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 22,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = stage_hook(stage_change("lava", panel_chips.ANY, "all")),
}

local icestage: Chip = {
    codes = { "C", "G", "M", "Q", "T", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 20,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = stage_hook(stage_change("ice", panel_chips.ANY, "all")),
}

local grassstg: Chip = {
    codes = { "E", "J", "R", "W", "Z", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 10,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = stage_hook(stage_change("grass", panel_chips.ANY, "all")),
}

local sandstge: Chip = {
    codes = { "B", "C", "Q", "U", "W", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 18,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = stage_hook(stage_change("sand", panel_chips.ANY, "all")),
}

local metlstge: Chip = {
    codes = { "D", "G", "M", "O", "S", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 26,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = stage_hook(stage_change("metal", panel_chips.ANY, "all")),
}

local snctuary: Chip = {
    codes = { "A", "C", "E", "L", "S" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 54,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = stage_hook(stage_change("holy", panel_chips.OWN_AREA, "all")),
}

return {
    holypanl = holypanl,
    lavastge = lavastge,
    icestage = icestage,
    grassstg = grassstg,
    sandstge = sandstge,
    metlstge = metlstge,
    snctuary = snctuary,
}
