--!strict
-- StarMan's Controller-3 Falling Star (BR4J 0x080BEE86, Attack 0xA5 + Effect 0x17 sparkles).
local collision = require("../rules/collision")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")
local warning = require("./warning")

-- BR4J Effect 0x17 (0x080ACAE4 / 0x080ACB24): 30-tick sparkle shower at the
-- star's landing coordinates (z = 5), spawning Effect 0 row 0x2E (10-17 anim 0)
-- with jitter mask 0x1F and random flip 0..3 whenever bit 2 of timer is set.
local star_sparkle = new.effect { sprite = asset.sprite("sparkle"), anim = 0, palette = 0, steps = 16 }
local star_sparkles = new.kind {
    id = "operator/star-sparkles",
    pool = "effect",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.timer = 30
            me:set_lifecycle("update")
        elseif me.lifecycle ~= "update" then
            me:free()
            return
        end
        me.timer -= 1
        if me.timer <= 0 then
            me:free()
            return
        end
        if bit32.btest(me.timer, 4) then
            local flip = bit32.band(battle.rng(), 3)
            battle.effect(battle.jitter(0x1F, me.pos), star_sparkle, flip)
        end
    end,
}

-- 080BEE86 acquires the target only at launch. Attack A5 waits
-- eight ticks, then covers 128 horizontal and 160 vertical pixels,
-- landing with Confusion (status_base 0x20) and Effect 0x17 sparkles.
local star_sprite = asset.sprite("falling-star")
local star_sound = asset.sound("falling-star")
local star = new.kind {
    id = "operator/star",
    pool = "attack",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(star_sprite)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me.visible = true
            me.timer = 40
            local x, y = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(x - me.facing * 0x80_0000, y, 0xA0_0000)
            battle.play_sound(star_sound)
            warning.panel(me, me.panel_x, me.panel_y, 40)
            me:set_lifecycle("update")
        elseif me.lifecycle == "update" then
            me.timer -= 1
            if me.timer < 32 then
                -- 080A8248 snapshots the position before this tick's move.
                if (32 - me.timer) % 3 == 0 then
                    battle.afterimage(me, me.pos, {
                        sprite = star_sprite, anim = 0, flip = me.alliance, lifetime = 12,
                        color_shader = 0xC1, shadow = "with_sprite",
                    })
                end
                local p = me.pos
                me.pos = Vec3.new(p.x + me.facing * 0x4_0000, p.y, p.z - 0x5_0000)
            end
            if me.timer == 0 then
                local cx, cy = field.center(me.panel_x, me.panel_y)
                battle.spawn(star_sparkles, Vec3.new(cx, cy, 0x5_0000))
                battle.hitbox(me, {
                    panel_x = me.panel_x, panel_y = me.panel_y, z = 0x5_0000, element = 0, region = regions.single,
                    self_type = collision.thrown, target = collision.hits_navis, hit_effect = sparks.plain,
                    damage = me.damage, stamina = 0, hit_mod = 3, status = statuses.confuse_480,
                })
                me.pos = Vec3.new(cx, cy, 0)
                me:set_lifecycle("destroy")
            end
            -- BR4J 0x080A8202: highlight whenever bit 2 of incremented counter (40 - timer) is set.
            if bit32.btest(40 - me.timer, 4) then field.highlight(me.panel_x, me.panel_y) end
        else
            me:destroy()
            return
        end
        me:update_sprite()
    end,
}

local function launch(me: Object, x: number, y: number)
    local o = battle.spawn(star)
    if o then
        o.alliance = me.alliance
        o.panel_x, o.panel_y = x, y
        o:set_damage_word(me.attack_damage)
    end
end

return { launch = launch }
