--!strict
-- EXE3 Battle MegaMan (sprite 00-00, 63 anims) animation indices, verified against A6BE (`bn3.gba`):
--   0x00..=0x07 : Style idle (0=Normal, 1=Guts, 2=Custom, 3=Team, 4=Shield, 5=Ground, 6=Shadow, 7=Bug) [0x080B042A]
--   0x08        : Flinch / drag [0x080B09E2, 0x080B0B0A]
--   0x09        : Hitstun / paralyze / freeze / bubble / deletion [0x080B06A4, 0x080B073C]
--   0x0A        : Move arrive / warp in [0x080B0CEE]
--   0x0B        : Move depart / warp out [0x080B0C9A]
--   0x0C..=0x13 : Buster shoot WITH built-in muzzle flash (0x0C + style_index) [0x080B0432, 0x080B0F12]
--   0x14..=0x1B : Buster blank / no-flash shoot (0x14 + style_index) [0x080B0436, 0x080B0EFA]
--   0x1D        : Sword swing [0x080B174A]
--   0x20 / 0x21 : Cannon raise / lower [0x080B1218, 0x080B12B6]
--   0x22        : Bomb throw [0x080B16A2]
--   0x23        : Wave / Yo-Yo / Ratton / RockArm throw [0x080B2B60, 0x080B329A, 0x080B3F14]
--   0x24 / 0x25 : PanlOut / ShockWav / Hammer / ZeusHamr swing & retract [0x080B1968, 0x080B2308, 0x080B23D4, 0x080B31EC]
--   0x2C        : GutsPunch / punch [0x080B2736]
--   0x36        : FlameThrower / Plasma / AirStrm / LavaCan hold [0x080B1BC2, 0x080B2AD4, 0x080B3FAC]
--   0x38        : AirShot shooter [0x080B258A]
--   0x39        : Dash / lunge [0x080B2938]

local api = require("../rules/api")

local anims = {}

anims.STYLE_INDEX = {
    normal = 0,
    guts = 1,
    custom = 2,
    team = 3,
    shield = 4,
    ground = 5,
    shadow = 6,
    bug = 7,
}

anims.FLINCH = 0x08
anims.REACTION = 0x09
anims.MOVE_ARRIVE = 0x0A
anims.MOVE_DEPART = 0x0B
anims.SWORD_SWING = 0x1D
anims.SWORD_HOLD = 0x1E
anims.SWORD_RECOVER = 0x1F
anims.CANNON_RAISE = 0x20
anims.CANNON_LOWER = 0x21
anims.BOMB_THROW = 0x22
anims.THROW_LOW = 0x23
anims.PANLOUT = 0x24
anims.PANLOUT_END = 0x25
anims.HAMMER = 0x24
anims.DASH_WINDUP = 0x28
anims.DASH_LAUNCH = 0x29
anims.DASH_FLY = 0x2A
anims.GUTPUNCH_BASE = 0x2B
anims.PUNCH = 0x2C
anims.TWISTER_WINDUP = 0x2D
anims.TWISTER_OPEN = 0x2E
anims.TWISTER_HOLD = 0x2F
anims.TWISTER_CLOSE = 0x30
anims.MAGNUM_AIM = 0x35
anims.FLAMETHROWER = 0x36
anims.FLAMETHROWER_HOLD = 0x37
anims.AIRSHOT = 0x38
anims.DASH = 0x39
anims.ROPE_WINDUP = 0x3A
anims.ROPE_HOLD = 0x3B
anims.ROPE_END = 0x3C
anims.LAVACAN_FIRE = 0x3D
anims.NOBEAM = 0x3E

function anims.style_index(me: Object): number
    return anims.STYLE_INDEX[api.style_type(me.alliance)] or 0
end

function anims.idle(me: Object): number
    return anims.style_index(me)
end

function anims.buster_shoot(me: Object): number
    return 0x0C + anims.style_index(me)
end

function anims.buster_blank(me: Object): number
    return 0x14 + anims.style_index(me)
end

return anims
