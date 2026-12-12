--!strict
-- Act00_Chip02_Cannon uses the tier for both the arm palette and the Atk12 impact.

local cannon = require("../lib/cannon")
local projectile = require("../lib/projectile")

local function make(id: string, codes: { string }, tier: number, shot: ProjectileVariant): ChipSpec
    return {
        codes = codes,
        element = "null",
        family = "null",
        class = "standard",
        rarity = tier,
        mb = 0,
        damage = 40 * (tier + 1),
        hit_param = 0,
        lockout = 0,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = cannon.action { id = id, arm = cannon.arm_look(tier), shot = shot },
    }
end

return {
    cannon = make("cannon", { "A", "B", "C", "D", "E" }, 0, projectile.variants.cannon),
    hicannon = make("hicannon", { "F", "G", "H", "I", "J" }, 1, projectile.variants.buster),
    ["m-cannon"] = make("m-cannon", { "K", "L", "M", "N", "O" }, 2, projectile.variants.charged_half),
}
