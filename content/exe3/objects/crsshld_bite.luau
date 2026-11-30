--!strict
-- EXE3 CrsShld / EverCrse counter-bite projectile (A6BE AttackObj[0x44] 0x080DE380):
--   Stage 0 (0x080DE474): 0c-03 anim 9 at z=0, probes down the row at 12 px/tick (collision.nothing vs hits_navis).
--   Stage 1 (0x080DE4AA): on touching a target, snaps to panel center and plays anim 10 (12t); at step 8 ([0x01]),
--   arms single-panel Null collision.attack (hit_mod=3 for CrsShld1-3, 0 for variant 3) and plays SFX 0x111.
--   Stage 2 (0x080DE4E0): disarms collision and finishes anim 10 (steps >= 12) before destroying.

local collision = require("../rules/collision")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local crsshld_bite = {}

local SHIELD_SPRITE = asset.sprite("reflector-shield") -- A6BE 0c-03
local BITE_SOUND = asset.sound("crsshld-bite") -- A6BE 0x111
local SPEED = 0x0C_0000 -- 12 px/tick
local PAL_BY_VARIANT = { 0, 1, 2, 0 } -- A6BE 0x080DE424

type State = { pal: number, stage: number, full_dmg: number }

local KIND = new.kind {
    id = "objects/crsshld-bite",
    pool = "attack",
    state = { pal = "u8", stage = "u8", full_dmg = "u32" },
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
            sprite.palette = PAL_BY_VARIANT[s.pal + 1] or 0
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 9, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:set_damage_word(0)
            me:setup_collision(collision.nothing, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local s = me.state :: State
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end

            if s.stage == 0 then
                if c.hit_flags ~= 0 then
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                    me.anim, me.anim_loaded = 10, 0xFF
                    s.stage = 1
                else
                    local p = me.pos
                    me.pos = Vec3.new(int.i32(p.x + me.facing * SPEED), p.y, 0)
                    local nx, ny = field.panel_at(me.pos.x, me.pos.y, me.alliance)
                    me.panel_x, me.panel_y = nx, ny
                    c.panel_x, c.panel_y = nx, ny
                    if not field.valid(nx, ny) then
                        c:set_region(nil)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                end
            elseif s.stage == 1 then
                -- anim 10 frames: [1t, 7t, 1t[0x01], 2t, 1t] -> [0x01] trigger fires after 8 steps
                if me.sprite.steps >= 8 then
                    me:set_damage_word(s.full_dmg)
                    local hit_mod = if s.pal == 3 then 0 else 3
                    me:setup_collision(collision.attack, collision.hits_navis, hit_mod)
                    c:set_hit_effect(sparks.heavy)
                    c:set_region(regions.single)
                    battle.play_sound(BITE_SOUND)
                    s.stage = 2
                end
            else
                c:set_region(nil)
                if me.sprite.steps >= 12 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end

            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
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
    local st = o.state :: State
    st.pal = pal
    st.stage = 0
    st.full_dmg = damage_word
    return o
end

return crsshld_bite
