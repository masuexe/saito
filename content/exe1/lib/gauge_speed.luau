--!strict
-- EXE1 permanent Custom Gauge speed controller (`SloGauge`, `FstGauge`).

local permanent = require("@exelib/gauge_speed/permanent")

return permanent.make {
    id = "gauge-speed",
    warning_sound = asset.sound("gauge-full"),
}
