--!strict
-- BR4J 08091294: actor 5C shows these layers on idle animation 0.
-- The navi chips and playable navis use the same sprites.
local face = require("@exelib/numbrman/face")
local follow_effect = require("@exelib/follow_effect")
local looks = require("@exelib/looks")
local visibility = require("@exelib/visibility")

local layers = {}

layers.numberman = face.make {
    id = "numbrman/face",
    sprite = asset.sprite("numberman-face"),
    follows_in_fight = true,
}
layers.aquaman = face.make {
    id = "aquaman/spout",
    sprite = asset.sprite("aquaman-spout"),
    follows_in_fight = true,
}
layers.windman = face.make {
    id = "windman/swirl",
    sprite = asset.sprite("windman-swirl"),
    follows_in_fight = true,
}
layers.rotors = face.make {
    id = "windman/rotors",
    sprite = asset.sprite("windman-rotors"),
    follows_in_fight = true,
}

-- His fist: the follow effect's look 5 (sprite 10-39), whose routine (0x080E5AC8) hides it but while he stands in his
-- animation 0, then shows it as he is, on his panel a pixel up, with his blending and mosaic; once the fight is on it
-- no longer runs while paused.
layers.metalman = follow_effect.make {
    id = "metalman/fist",
    sprite = asset.sprite("metalman-fist"),
    anim = 0,
    palette = 0,
    copies_visibility = false,
    update = function(me: Object)
        if battle.fighting() then
            me.run_while_paused = false
        end
        me.visible = false
        local owner = me.related1 :: Object
        if owner.anim ~= 0 then
            return
        end
        visibility.copy(me, owner)
        me.panel_x, me.panel_y = owner.panel_x, owner.panel_y
        me:set_coordinates_from_panel()
        looks.copy(me.sprite, owner.sprite, "alpha", "mosaic")
        local p = me.pos
        me.pos = Vec3.new(p.x, p.y - 0x10000, p.z)
    end,
}

-- The playable navi and its temporary images share these sprite pairs.
layers.overlays = {
    fireman = asset.sprite("fireman-flame"),
    knightman = asset.sprite("knightman-ball"),
    bass = asset.sprite("bass-cape"),
} :: { [string]: SpriteAsset }

-- BR4J 0800C192 / 0800C1D0. A chip's copy has its own layer, even while
-- the original player and its equipment are hidden. WindMan gets only the swirl.
function layers.equip_copy(owner: Object, stepping: FormOverlayStepping?)
    local key = battle.navi(owner.alliance).navi.id or ""
    local sprite = layers.overlays[key]
    if sprite then
        owner.related2 = battle.form_overlay(owner, {
            sprite = sprite,
            stepping = stepping or (if key == "knightman" then "normal" else "while_dimmed"),
            owner_palette = true,
        })
    elseif key == "windman" then
        owner.related2 = layers.windman.spawn(owner)
    elseif key == "aquaman" then
        owner.related2 = layers.aquaman.spawn(owner)
    end
end

function layers.remove_copy_layer(owner: Object)
    local layer = owner.related2
    if layer then
        owner.related2 = nil
        layer:set_lifecycle("destroy")
    end
end

return layers
