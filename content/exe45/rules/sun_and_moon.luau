--!strict
-- EXE4.5 RedSun / BlueMoon Giga chip damage: uses base damage without rival-win scaling.

local sun_and_moon = {}

function sun_and_moon.damage(base: number): (side: number, chip: Chip) -> number
    return function(_side: number, _chip: Chip): number
        return base
    end
end

return sun_and_moon
