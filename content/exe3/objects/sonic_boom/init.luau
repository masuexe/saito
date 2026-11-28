--!strict
-- EXE3 SonicBoom projectile (AttackObj 0x31, A6BE 0x080DBD9C; used by AntiSwrd counter and VarSwrd).

local collision = require("../rules/collision")
local common = require("@exelib/swords/sonic_boom")

local sonic_boom = {}

-- ROM palette table 0x080DBE58: [null=0, fire=2, aqua=5, elec=4, wood=8].
sonic_boom.kind = common.make_kind("sonic-boom", {
    sprite = asset.sprite("sword-slash"),
    z = 0x10_0000,
    piercing_palette = 0,
    element_mask = 7,
    palettes = { [0] = 0, [1] = 2, [2] = 5, [3] = 4, [4] = 8 },
    is = collision.slash,
    hits = collision.hits_navis,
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
