--!strict
-- EXE3's plus chips (Atk+10, Atk+30, Elem+30, Navi+20/40) sparkle when used standalone (A6BE 0x080B226E, SFX 0xB6).

local rising_bubble = require("../objects/rising_bubble")
local sparkle = require("@exelib/instant/sparkle")

local plus = {}

plus.sparkle = sparkle.make(rising_bubble.kind, asset.sound("arrive"))

function plus.spawner(_bonus: number): (user: Object, element: number, damage: number) -> ()
    return function(user: Object, _element: number, _damage: number)
        plus.sparkle(user)
    end
end

return plus
