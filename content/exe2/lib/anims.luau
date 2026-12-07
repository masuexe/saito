--!strict
-- EXE2 Battle MegaMan (`00-00`, 57 anims `0..=56`) animation indices, verified against AE2E (`0x0808508E..0x08089140`):
--   Idle:  0 (Normal & HubStyle), 44 (Guts), 45 (Custom), 46 (Team), 47 (Shield) [0x0808509E..0x080850BA]
--   Shoot: 6 (Normal & HubStyle), 50 (Guts), 51 (Custom), 52 (Team), 53 (Shield) [0x080850AC..0x080850BC]
--   1  : Flinch (23t) [0x080856F0]
--   2  : Reaction / freeze / bubble / paralyze / knockback / deletion [0x08085326, 0x08085774]
--   4  : Move arrive / warp-in (4t) [0x080858A8]
--   5  : Move depart / warp-out (4t) [0x08085866]
--   7  : Sword swing (22t) [0x080868CA]
--   8  : Sword recover (7t) [0x08086944]
--   9  : Cannon raise (27t) [0x08086608]
--   10 : Cannon lower (5t) [0x0808666C]
--   11 : Bomb throw (22t) [0x080867BC]
--   12 : Low / ground throw (3t loop)
--   13 : PanlOut / ShockWav / Hammer swing (32t) [0x08086DF0]
--   14 : PanlOut / Hammer retract (5t)
--   22 : Dash lunge [0x08087B3C]
--   25..28 : Twister windup (11t), open (1t), hold (3t loop), close (5t) [0x08087D50..0x08087DCE]
--   40 : GutPunch / punch (30t) [0x08087324]
--   41..43 : AntiDmg / BodyGrd ninja start, throw, hold [0x08088FEE..0x08089050]
--   48..49 : Flamethrower / ZapRing arm extend (15t) & hold (10t loop) [0x08087080..0x08087274]

local api = require("../rules/api")

local anims = {}

anims.STYLE_INDEX = {
    normal = 0,
    guts = 1,
    custom = 2,
    team = 3,
    shield = 4,
    hub = 5,
}

local IDLE_BY_STYLE: { [string]: number } = {
    normal = 0,
    guts = 44,
    custom = 45,
    team = 46,
    shield = 47,
    hub = 0,
}

local SHOOT_BY_STYLE: { [string]: number } = {
    normal = 6,
    guts = 50,
    custom = 51,
    team = 52,
    shield = 53,
    hub = 6,
}

anims.FLINCH = 1
anims.REACTION = 2
anims.MOVE_ARRIVE = 4
anims.MOVE_DEPART = 5
anims.BUSTER = 6
anims.SWORD_SWING = 7
anims.SWORD_HOLD = 7
anims.SWORD_RECOVER = 8
anims.CANNON_RAISE = 9
anims.CANNON_LOWER = 10
anims.BOMB_THROW = 11
anims.THROW_LOW = 12
anims.PANLOUT = 13
anims.PANLOUT_END = 14
anims.HAMMER = 13
anims.BOW_DRAW = 18
anims.BOW_FIRE = 19
anims.BOW_RETRACT = 20
anims.DASH = 22
anims.DASH_PRE = 23
anims.DASH_FLY = 24
anims.TWISTER_WINDUP = 25
anims.TWISTER_OPEN = 26
anims.TWISTER_HOLD = 27
anims.TWISTER_CLOSE = 28
anims.GUTPUNCH_BASE = 40
anims.PUNCH = 40
anims.NINJA_START = 41
anims.NINJA_THROW = 42
anims.NINJA_HOLD = 43
anims.FLAMETHROWER = 48
anims.FLAMETHROWER_HOLD = 49
anims.ZAPRING = 48
anims.ZAPRING_HOLD = 49
anims.THROW_ARM = 37
anims.GTSSHOOT_WINDUP = 38
anims.GTSSHOOT_FLY = 39
anims.GTSSHOOT_HIT = 39
anims.KUNAI_THROW = 54
anims.PUNCH_COMBO = 55
anims.SLASHER_SWING = 56

function anims.style_index(me: Object): number
    return anims.STYLE_INDEX[api.style_type(me.alliance)] or 0
end

function anims.idle(me: Object): number
    return IDLE_BY_STYLE[api.style_type(me.alliance)] or 0
end

function anims.buster_shoot(me: Object): number
    return SHOOT_BY_STYLE[api.style_type(me.alliance)] or 6
end

function anims.buster_blank(me: Object): number
    return SHOOT_BY_STYLE[api.style_type(me.alliance)] or 6
end

return anims
