--!strict
-- OSS permanent Custom Gauge speed controller (`SloGauge`, `FstGauge`).
-- Flashes the warning arrow with no beep SFX, matching EXE1/OSS Dim[26].

local permanent = require("@exelib/gauge_speed/permanent")

return permanent.make {
    id = "gauge-speed",
}
