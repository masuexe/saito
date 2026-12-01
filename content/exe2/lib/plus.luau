--!strict
-- EXE2's Plus chips (Atk+10, Atk+20, Atk+30, Fire+40, Aqua+40, Wood+40, Elec+40, Navi+20, Navi+40) standalone sparkle.

local rising_bubble = require("../objects/rising_bubble")
local sparkle = require("@exelib/instant/sparkle")

local plus = {}

plus.sparkle = sparkle.make(rising_bubble.kind, asset.sound("areagrab-blocked"))

function plus.spawner(_bonus: number): (user: Object, element: number, damage: number) -> ()
    return function(user: Object, _element: number, _damage: number)
        plus.sparkle(user)
    end
end

return plus
