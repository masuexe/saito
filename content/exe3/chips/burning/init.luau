--!strict

local anims = require("../lib/anims")
local collision = require("../rules/collision")
local element = require("@exelib/element")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local FLAME_SOUND = asset.sound("damage") -- A6BE 0x80
local FIRE_PILLAR_SPRITE = asset.sprite("fire-pillar")

-- 11d. Burning (0x074): A6BE Fam 0x24 sub 1 (`0x080B3316` -> Atk 0x3B `0x080DD300`, `lockout = 48`):
--      2-stage `+` fire cross (`10-22` `with_sprite`, `anim 0` 3t -> `anim 1` 15t -> `anim 2` 3t, SFX `0x80` x2)
--      centered 1 panel ahead `(x+dir, y)` (only activates if MegaMan stands on a solid panel; intangible during cast)!
type BurnPillarState = { stage: number, tick: number }

local BURN_PILLAR_KIND = new.kind {
    id = "burning/burning-pillar",
    pool = "attack",
    state = { stage = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(FIRE_PILLAR_SPRITE)
            -- ROM 0x080DD328: `10-22` uses `with_sprite` (`0x08002DB8`), `set_flip(0)`.
            sprite.shadow = "with_sprite"
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local s = me.state :: BurnPillarState
            s.stage = 0
            s.tick = 3
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.fire)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: BurnPillarState
            s.tick -= 1
            if s.tick <= 0 then
                if s.stage == 0 then
                    me.anim, me.anim_loaded = 1, 0xFF
                    s.stage = 1
                    s.tick = 15
                elseif s.stage == 1 then
                    me.anim, me.anim_loaded = 2, 0xFF
                    s.stage = 2
                    s.tick = 3
                else
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function spawn_burn_pillar(me: Object, px: number, py: number, damage: number)
    if not field.valid(px, py) or not field.solid(px, py) then
        return
    end
    local f = battle.spawn(BURN_PILLAR_KIND)
    if f then
        f.panel_x, f.panel_y = px, py
        f.alliance, f.flip = me.alliance, me.flip
        f.element = 1
        f:set_damage_word(damage)
    end
end

type BurnActState = { timer: number, active: boolean }

local BURNING_ACTION = new.action {
    id = "burning/action",
    state = { timer = "u16", active = "bool" },
    update = function(me: Object, s: BurnActState)
        if me.step_init == 0 then
            me:set_animation(anims.THROW_LOW)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            s.active = false
            me.step_init = 4
            return
        end
        s.timer += 1
        local cx = me.panel_x + me.facing
        local cy = me.panel_y
        local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
        if s.timer == 12 then
            -- ROM 0x080B3362 + 00-00 anim 0x23 (`34t`, `[0x01]` at tick 12): checks MegaMan's OWN panel solid before casting!
            if field.solid(me.panel_x, me.panel_y) then
                s.active = true
                me:set_status("untouchable", true)
                spawn_burn_pillar(me, cx, cy, damage)
                battle.play_sound(FLAME_SOUND)
            end
        elseif s.timer == 22 and s.active then
            for _, off in { { 0, -1 }, { 0, 1 }, { me.facing, 0 }, { -me.facing, 0 } } do
                spawn_burn_pillar(me, cx + off[1], cy + off[2], damage)
            end
            battle.play_sound(FLAME_SOUND)
        elseif (s.active and s.timer >= 44) or (not s.active and s.timer >= 34) then
            me:set_status("untouchable", false)
            me:exit_attack()
        end
    end,
}

local chips: { [string]: Chip } = {
    burning = {
        action = BURNING_ACTION,
        codes = { "A", "F", "L", "R", "S" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 3,
        mb = 42,
        damage = 150,
        hit_param = 0,
        lockout = 48,
        flags = { "has_damage", "standard_library", "library" },
    },
}

return chips
