--!strict
-- EXE3 CrsShld / EverCrse counter-bite projectile (A6BE AttackObj[0x44] 0x080DE380):
--   0c-03 anim 9, travels straight down the row at 12 px/tick, 1-panel Null hit, SFX 0x111.

local collision = require("../rules/collision")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local crsshld_bite = {}

local SHIELD_SPRITE = asset.sprite("reflector-shield") -- A6BE 0c-03
local BITE_SOUND = asset.sound("crsshld-bite") -- A6BE 0x111
local SPEED = 0x0C_0000 -- 12 px/tick

type State = { pal: number }

local KIND = new.kind {
    id = "objects/crsshld-bite",
    pool = "attack",
    state = { pal = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: State
            me.visible = true
            local sprite = me.sprite
            sprite:load(SHIELD_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = s.pal
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 9, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(BITE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * SPEED), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

function crsshld_bite.spawn(owner: Object, damage_word: number, pal: number): Object?
    local sx = owner.panel_x + owner.facing
    if not field.valid(sx, owner.panel_y) then
        return nil
    end
    local o = battle.spawn(KIND)
    if not o then
        return nil
    end
    o.panel_x, o.panel_y = sx, owner.panel_y
    o.alliance, o.flip = owner.alliance, owner.flip
    o.element = 0
    o:set_damage_word(damage_word)
    ;(o.state :: State).pal = pal
    return o
end

return crsshld_bite
