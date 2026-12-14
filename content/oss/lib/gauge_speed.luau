--!strict
-- OSS permanent Custom Gauge speed controller (`SloGauge`, `FstGauge`).
-- B6XJ OV0 0x02069944 (`SloFstGauge_Banner`): plays SFX 0x66 (`102`) every 16 frames.

local permanent = require("@exelib/gauge_speed/permanent")

return permanent.make {
    id = "gauge-speed",
    warning_sound = asset.sound("gauge-warn"),
}
