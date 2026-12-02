--!strict
-- EXE3 Mole1-3 submerged underground hole visual (`Eff[0x0B][2]`, A6BE 0x080B5334..0x080B533E):
--   - Sprite `14-12` (`underground-hole`), `anim = 0`, `palette = 0`, `flip = 0`
--   - `shadow = "ground"`, `under_objects = true`, tracks `me.related1` at `(p.x, p.y, 0)` while `submerged`.

local visibility = require("@exelib/visibility")

local hole = {}

local HOLE_SPRITE = asset.sprite("underground-hole") -- A6BE 14-12

local function sync(me: Object, owner: Object)
    local p = owner.pos
    me.pos = Vec3.new(p.x, p.y, 0)
    me.flip = 0
    me.visible = true
    visibility.hide_from_blind(me)
    me:update_sprite()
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
    me.anim, me.anim_loaded = 0, 0
    sprite:set_animation(0)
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
