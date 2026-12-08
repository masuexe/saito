--!strict
-- EXE2 SloGauge (Chip 150) and FstGauge (Chip 151) dimming controller (AE2E `0x080C610C`):
-- Permanently sets Custom Gauge fill speed to `0x10` (1024f) or `0x40` (256f) for the round.

local permanent = require("@exelib/gauge_speed/permanent")

return permanent.make {
    id = "gauge-speed",
    warning_sound = asset.sound("program-advance-part"),
    wait_ticks = 0x46,
    strict_zero = false,
}
