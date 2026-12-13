--!strict
-- EXE1 permanent Custom Gauge speed controller (`SloGauge`, `FstGauge`).
-- AREE `Dim1A_Gauge` (`0x08099DA4`) / `SloFstGauge_Banner` (`0x08007250`) flash the arrow with no beep SFX.

local permanent = require("@exelib/gauge_speed/permanent")

return permanent.make {
    id = "gauge-speed",
}
