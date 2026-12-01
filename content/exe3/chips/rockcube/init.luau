--!strict
-- EXE3 RockCube (0x08D, ROM Dimming 2 A6BE 0x080F8CB8 -> AtkObj 0x12 row 1 0x080D7A8E):
--   - Places a 200-HP neutral RockCube (`10-08` `rockcube-obj`, `shadow = "ground"`, `class = 0` up to 2/side)
--     on `(user.panel_x + facing, user.panel_y)` with SFX `0x93` (`fade`) and waits 60 ticks (`0x3C`) before undimming.
--   - Obstacle behavior lives in `content/exe3/objects/cube/init.luau` (shared with stage-placed Rock/Metal/Ice cubes).

local cube = require("../objects/cube")
local dimming_chips = require("@exelib/dimming")

local PLACE_SOUND = asset.sound("fade") -- A6BE 0x93
local WAIT = 60

local CONTROLLER = new.kind {
    id = "rockcube/controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "RockCube",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local user = me.related1
                local px = if user then user.panel_x else me.panel_x
                local py = if user then user.panel_y else me.panel_y
                local dir = if user then user.facing else (if me.alliance == 0 then 1 else -1)
                local tx = px + dir
                if field.valid(tx, py) then
                    local o = battle.spawn(cube.rock_kind, Vec3.new(py, me.alliance, 0))
                    if o then
                        o.panel_x, o.panel_y = tx, py
                        o.alliance = me.alliance
                        o:set_damage_word(cube.SLIDE_DAMAGE)
                        o.run_while_dimmed = true
                        obstacle.register(o, me.alliance, 0)
                    end
                end
                battle.play_sound(PLACE_SOUND)
                me.timer = WAIT
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local rockcube: Chip = {
    codes = { "A", "C", "E", "H", "R", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 0,
    mb = 9,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        return dimming_chips.spawn(CONTROLLER, user, spec, true)
    end,
}

return { rockcube = rockcube }
