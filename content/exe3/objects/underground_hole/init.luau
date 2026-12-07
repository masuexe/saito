--!strict
-- EXE3 Mole1-3 submerged underground hole visual (`Eff[0x0B][2]`, A6BE 0x080B5334..0x080B533E):
--   - Sprite `14-12` (`underground-hole`), `palette = 0`, `flip = 0`
--   - `anim = 0` idle open hole, `anim = 1` closing on move depart (`0x080B0C98`, owner `anim == 0x0B`),
--     `anim = 2` opening on move arrive (`0x080B0CEE`, owner `anim == 0x0A`)
--   - `shadow = "ground"`, `under_objects = true`, tracks `me.related1` at `(p.x, p.y, 0)` while `submerged`.

local visibility = require("@exelib/visibility")

local hole = {}

local HOLE_SPRITE = asset.sprite("underground-hole") -- A6BE 14-12
local MOVE_ARRIVE_ANIM = 0x0A
local MOVE_DEPART_ANIM = 0x0B

local function hole_anim_for(owner: Object): number
    local a = owner.anim
    if a == MOVE_DEPART_ANIM then
        return 1
    elseif a == MOVE_ARRIVE_ANIM then
        return 2
    end
    return 0
end

local function sync(me: Object, owner: Object)
    local p = owner.pos
    me.pos = Vec3.new(p.x, p.y, 0)
    me.flip = 0
    me.visible = true
    visibility.hide_from_blind(me)
    local want = hole_anim_for(owner)
    if me.anim ~= want then
        me.anim, me.anim_loaded = want, 0xFF
    end
    if not battle.dimmed() then
        me:update_sprite()
    end
end

local function is_submerged(owner: Object?): boolean
    return owner ~= nil and owner.active and owner.has_collision and owner:status("submerged")
end

local function init(me: Object)
    local owner = me.related1
    if not is_submerged(owner) then
        me:free()
        return
    end
    local sprite = me.sprite
    sprite:load(HOLE_SPRITE)
    sprite.shadow = "ground"
    sprite.under_objects = true
    me.flip = 0
    me.run_while_dimmed = true
    local want = hole_anim_for(owner :: Object)
    me.anim, me.anim_loaded = want, 0xFF
    me:set_lifecycle("update")
    sync(me, owner :: Object)
end

local function tick(me: Object)
    local owner = me.related1
    if not is_submerged(owner) then
        me:free()
        return
    end
    sync(me, owner :: Object)
end

hole.kind = new.kind {
    id = "underground-hole",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            init(me)
        elseif l == "update" then
            tick(me)
        else
            me:free()
        end
    end,
}

return hole
