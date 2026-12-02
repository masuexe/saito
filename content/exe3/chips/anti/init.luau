--!strict
-- EXE3 Trap chips: AntiNavi (0x0BE), AntiDmg (0x0BF), AntiSwrd (0x0C0), AntiRecv (0x0C1).
-- Armed via native `battle.set_linked` (ROM DimmingEffect 32, A6BE 0x080FAA0C: hidden telop,
-- arm SFX 0x91 `invisible`), triggering native engine trap hooks (`AntiNavi`, `AntiDamage`,
-- `AntiSword`, `AntiRecovery`).

local dimming_chips = require("@exelib/dimming")

local ARM_SOUND = asset.sound("invisible")
-- A6BE 0x080FAAA6 (10t) + 0x080FAAC6 (30t) = 40 ticks post-arm hold before undimming.
local WAIT = 40

type TrapState = {
    chip: Chip?,
    bonus: number,
}

local TRAP_KIND = new.kind {
    id = "anti/controller",
    pool = "effect",
    state = { chip = "chip", bonus = "u16" },
    update = dimming_chips.phases {
        name = "Trap",
        hidden = true,
        effect = function(me: Object)
            if me.phase_init == 0 then
                battle.clear_linked(me.alliance)
                local user = me.related1 or battle.player(me.alliance)
                if user then
                    local s = me.state :: TrapState
                    battle.set_linked(user.alliance, {
                        chip = s.chip,
                        bonus = s.bonus,
                        damage = bit32.bor(me.damage, bit32.lshift(me.stamina, 16)),
                        owner = user,
                        object = nil,
                    })
                end
                battle.play_sound(ARM_SOUND)
                me.timer = WAIT
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t < 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function trap_hook(user: Object, spec: DimmingChipSpec): Object?
    local o = dimming_chips.spawn(TRAP_KIND, user, spec, true)
    if o then
        local s = o.state :: TrapState
        s.chip = spec.chip
        s.bonus = spec.bonus
    end
    return o
end

local antinavi: Chip = {
    codes = { "A", "M", "N", "V", "W" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 60,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    trap = "anti_navi",
    dimming = trap_hook,
}

local antidmg: Chip = {
    codes = { "C", "F", "H", "M", "S" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 45,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    trap = "anti_damage",
    dimming = trap_hook,
}

local antiswrd: Chip = {
    codes = { "B", "K", "R", "U", "Y" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 68,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    trap = "anti_sword",
    dimming = trap_hook,
}

local antirecv: Chip = {
    codes = { "B", "D", "E", "O", "S" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 73,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    trap = "anti_recovery",
    dimming = trap_hook,
}

return {
    antinavi = antinavi,
    antidmg = antidmg,
    antiswrd = antiswrd,
    antirecv = antirecv,
}
