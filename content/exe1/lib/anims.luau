--!strict
-- EXE1 MegaMan `00-00` animation indices (`AREE` `Act00_MegaMan` verified).

local anims = {}

function anims.idle(_me: Object): number
    return 0
end

function anims.reaction(_me: Object): number
    return 3
end

function anims.buster_shoot(_me: Object): number
    return 4
end

function anims.buster_blank(_me: Object): number
    return 4
end

function anims.sword_swing(_me: Object): number
    return 6
end

function anims.cannon_raise(_me: Object): number
    return 8
end

function anims.cannon_lower(_me: Object): number
    return 9
end

return anims
