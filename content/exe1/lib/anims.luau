--!strict
-- EXE1 MegaMan `00-00` animation indices.

local anims = {}

function anims.idle(_me: Object): number
    return 0
end

function anims.buster_shoot(_me: Object): number
    return 6
end

function anims.buster_blank(_me: Object): number
    return 6
end

function anims.sword_swing(_me: Object): number
    return 5
end

return anims
