--!strict
-- EXE1 chip-use rules (Gen-1 immediate action exit and plain hand semantics).

return {
    leave_on_use = true,
    anti_navi_sparkle = { dy = 0, z = 16 },
    mark_damage = { 0, 0, 0, 0, 0, 0, 0, 0 },
    mark_heals = 0,
    beat_spares_dark = false,
    beat_takes_pa = false,
    window_hides_every_console = false,
    charged_null_alt_routine = false,
    refused_keeps_chip = false,
}
