--!strict
-- EXE3 SloGauge (0x09D) and FstGauge (0x09E) dimming controller (ROM Dimming 30, A6BE 0x080FA608):
-- Permanently sets the custom gauge fill rate to 0x10 (SloGauge) or 0x40 (FstGauge) for the rest
-- of the battle (`0x080FA684`), blinking the HUD warning for 70 ticks (`0x46`, `0x080FA676`).

local permanent = require("@exelib/gauge_speed/permanent")

return permanent.make {
    id = "gauge-speed",
    warning_sound = asset.sound("program-advance-part"),
    wait_ticks = 0x46,
    strict_zero = true,
}
