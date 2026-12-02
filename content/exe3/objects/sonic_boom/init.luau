--!strict
-- EXE3 SonicBoom projectile (AttackObj 0x31, A6BE 0x080DBD9C; used by AntiSwrd counter and VarSwrd).

local collision = require("../rules/collision")
local common = require("@exelib/swords/sonic_boom")
local sparks = require("../lib/sparks")

local sonic_boom = {}

-- A6BE 0x080DBD9C: z = 0 (0x080DBE04); ROM palette table 0x080DBE58 [0=Null:0, 1=Elec:2, 2=Heat:5, 3=Aqua:4, 4=Wood:8]
-- mapped to Saito element order [0=Null:0, 1=Fire:5, 2=Aqua:4, 3=Elec:2, 4=Wood:8].
sonic_boom.kind = common.make_kind("sonic-boom", {
    sprite = asset.sprite("sword-slash"),
    z = 0,
    piercing_palette = 0,
    element_mask = 7,
    palettes = { [0] = 0, [1] = 5, [2] = 4, [3] = 2, [4] = 8 },
    is = collision.slash,
    hits = collision.hits_navis,
    spark = sparks.shock,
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
