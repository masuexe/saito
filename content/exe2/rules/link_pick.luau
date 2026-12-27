--!strict
-- SioBuildInitPkt (AE2E 08006750 / AE2J 08006740) draws one of 64
-- encounters uniformly, independently of the eight backgrounds.
local stages = require("../stages")
local encounters: { StageDef } = {}
for i = 1, 64 do
    encounters[i] = if i == 57 then stages.comp else stages["zone-" .. i]
end

return {
    stages = encounters,
    first_round_stages = #encounters,
    match_stages = encounters,
    legacy_stages = {
        stages["gas-comp"],
        stages["bomb-comp"],
        stages["mother-comp"],
        stages["castle-comp"],
        stages["airplane-comp"],
        stages["yumland-area"],
        stages["netopia-square"],
    },
}
