--!strict
-- EXE2 SonicBoom wave projectile (AE2E Attack 0x31 @ 0x080AB8D0; used by AntiSwrd counter and VarSwrd).

local collision = require("../rules/collision")
local common = require("@exelib/swords/sonic_boom")

local BALLOON_999_BIT = 0x0000_1000
local HITS_MASK = 0x3F80_0000
local ELEMBALL_ONLY_HITS = 0x0300_0000

local sonic_boom = {}

sonic_boom.kind = common.make_kind("sonic-boom", {
    sprite = asset.sprite("dash"), -- AE2E `Atk31` (`0x080AB7EE`): `"0c-09"` `anim 0`
    z = 0,
    piercing_palette = 0,
    element_mask = 7,
    palettes = { [0] = 0, [1] = 5, [2] = 4, [3] = 2, [4] = 8 },
    is = collision.slash,
    hits = collision.hits_navis,
    linger_on_hit = function(_me: Object, hit_flags: number): boolean
        -- When the EXE2 Balloon 999 toggle is enabled, linger ONLY when hitting AquaBall/ElecBall/HeatBall
        -- (never on Prism, RockCube, or Navis).
        return bit32.btest(battle.effects(), BALLOON_999_BIT)
            and bit32.band(hit_flags, HITS_MASK) == ELEMBALL_ONLY_HITS
    end,
})

function sonic_boom.throw(
    owner: Object,
    x: number,
    y: number,
    element: number,
    damage: number,
    boom: SonicBoom
): Object?
    return common.throw(sonic_boom.kind, owner, x, y, element, damage, boom)
end

return sonic_boom
