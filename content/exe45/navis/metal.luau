--!strict
-- BR4J attack 8F (080A5C2A). The middle path is straight. From an outer
-- row the blade crosses the far column and returns along the other edge.
local collision = require("../rules/collision")
local sparks = require("../lib/sparks")
local metal = {}
local blade = asset.sprite("metal-blade")
local press = asset.sprite("junk-press")
local speed = 0x4_0000

local function finish(me: Object)
    me.visible = false
    me.collision:set_region(nil)
    me:set_lifecycle("destroy")
end

local function fly(me: Object)
    local c = me.collision
    c:remove()
    me:hit_spark()
    if c.hit_flags ~= 0 then
        finish(me)
        return
    end
    local p = me.pos
    local d = me.facing
    local row = me.action
    local far = if d == 1 then 6 else 1
    local x = field.center(far, row)
    local _, y = field.center(far, 4 - row)
    if me.timer2 == 0 and row ~= 2 and p.x == x then
        me.timer2 = 1
    elseif me.timer2 == 1 and p.y == y then
        me.timer2 = 2
    end
    if me.timer2 == 1 then
        me.pos = Vec3.new(p.x, p.y + (2 - row) * speed, p.z)
    else
        me.pos = Vec3.new(p.x + (if me.timer2 == 2 then -d else d) * speed, p.y, p.z)
    end
    me:set_panel_from_coordinates()
    if not field.valid(me.panel_x, me.panel_y) then
        finish(me)
        return
    end
    me:update_collision_panels()
    c:present()
end

local function load(me: Object, sprite: SpriteAsset)
    me.sprite:load(sprite)
    me.sprite.shadow = if sprite == press then "with_sprite" else "ground"
    me.sprite:set_flip(bit32.bxor(me.alliance, me.flip))
    me.visible = true
    me.anim, me.anim_loaded = 0, 0xFF
    me:set_coordinates_from_panel()
    me:set_lifecycle("update")
end

local disc = new.kind {
    id = "operator/metal-blade",
    pool = "attack",
    update = function(me: Object)
        if me.lifecycle == "init" then
            load(me, blade)
            me.action, me.timer2 = me.panel_y, 0
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            -- BR4J Attack 8F (0x080A5C6E..0x080A5C7A): collision 7/5 (slash / hits_navis), mod 3, spark 6 (heavy).
            me:setup_collision(collision.slash, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:present()
        elseif me.lifecycle == "update" then
            fly(me)
        else
            me:destroy()
            return
        end
        me:update_sprite()
    end,
}

-- BR4J native attack 69 (0809402A). The artwork stays two cells ahead.
-- The leading edge starts at +48 pixels and sweeps 10 pixels per tick.
local regions = require("@exelib/regions")
local crusher = new.kind {
    id = "operator/junk-press",
    pool = "attack",
    update = function(me: Object)
        if me.lifecycle == "init" then
            load(me, press)
            local p = me.pos
            me.pos = Vec3.new(p.x + me.facing * 0x50_0000, p.y, p.z)
            me.timer = 0
        elseif me.lifecycle ~= "update" then
            me:destroy()
            return
        end
        -- 08094090 stops probing when animation 0 ends. The last frame
        -- remains attached until action 6F releases it or is interrupted.
        local owner = me.related1
        if not owner or owner.anim ~= 15 or not owner:status("using_action") or owner:status("dead") then
            me:destroy()
            return
        end
        me.visible = owner.visible
        if me.timer >= 26 then return end
        local offset = (48 + (me.timer + 1) * 10 + 20) // 40
        local x, y = me.panel_x + offset * me.facing, me.panel_y
        if field.valid(x, y) then
            field.highlight(x, y)
            if offset ~= me.timer2 then
                me.timer2 = offset
                battle.hitbox(me, {
                    panel_x = x, panel_y = y, element = 0, z = 0, region = regions.single,
                    target = collision.hits_navis, self_type = collision.breaking, hit_effect = sparks.breaking,
                    damage = me.damage, stamina = 0, hit_mod = 3,
                })
            end
        end
        me.timer += 1
        me:update_sprite()
    end,
}

function metal.launch(me: Object, is_press: boolean)
    local o = battle.spawn(if is_press then crusher else disc)
    if o then
        if is_press then o.related1 = me end
        o.alliance, o.flip = me.alliance, if is_press then 0 else me.flip
        o.panel_x, o.panel_y = me.panel_x, me.panel_y
        o:set_damage_word(me.attack_damage)
    end
end
return metal
