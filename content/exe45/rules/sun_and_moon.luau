--!strict
-- EXE4.5 RedSun / BlueMoon Giga chip damage (BR4J 0x0801ADA7 / 0x0801ADDF):
-- `IsRealOperation()` (0x08045280) always returns 1, bypassing EXE4's rival-win
-- scaling and returning `base + 200` (RedSun = 300, BlueMoonRay = 400).

local sun_and_moon = {}

function sun_and_moon.damage(base: number): (side: number, chip: Chip) -> number
    return function(_side: number, _chip: Chip): number
        return base + 200
    end
end

return sun_and_moon
