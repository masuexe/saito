--!strict

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local element = require("@exelib/element")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local function panel_has_obstacle(x: number, y: number): boolean
    for _, obj in field.all_objects() do
        if obj.active and obj.panel_x == x and obj.panel_y == y and obstacle.present(obj) then
            return true
        end
    end
    return false
end
local DASH_SOUND = asset.sound("dash") -- A6BE 0xB4
local BURST_SOUND = asset.sound("burst") -- A6BE 0x94
local CONDOR_LOOK = attachment.look { sprite = asset.sprite("boomer"), palette = 1 } -- A6BE 0c-1e pal 1

-- 11c. Condor (0x073): A6BE Fam 0x21 sub 1 (`0x080B2F62`, `lockout = 8`):
--      50t windup (`0x28` + `0c-1e` pal 1 anim 0, SFX `0xB4`) -> 7t launch (`0x29` + anim 1) ->
--      intangible (`untouchable`) dash at 14 px/t (`0x2A` + anim 2, SFX `0x94`), hitting 1 panel ahead
--      (`z = 24px`, `sparks.heavy`, `collision.attack`, `hit_mod = 3`) and stopping BEFORE obstacles!
type CondorState = { timer: number, orig_x: number, hit_cd: number, stage: number }
type CondorHitState = { life: number }

local CONDOR_HIT_KIND = new.kind {
    id = "condor/condor-hit",
    pool = "attack",
    state = { life = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = false
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            me.element = 0
            ;(me.state :: CondorHitState).life = 2
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: CondorHitState
            s.life -= 1
            if s.life <= 0 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c:present()
        else
            me:destroy()
        end
    end,
}

local function condor_finish_dash(me: Object, s: CondorState)
    s.stage = 3
    s.timer = 0
    me.related1 = nil
    me.panel_x = s.orig_x
    me:set_coordinates_from_panel()
    me:set_animation(anims.MOVE_ARRIVE)
    me:set_status("untouchable", false)
    if me.has_collision then
        me.collision:set_region(regions.single)
        me:update_collision_panels()
    end
end

local function condor_hit_ahead(me: Object)
    local ax = me.panel_x + me.facing
    if field.valid(ax, me.panel_y) then
        local h = battle.spawn(CONDOR_HIT_KIND)
        if h then
            h.panel_x, h.panel_y = ax, me.panel_y
            h.alliance, h.flip = me.alliance, me.flip
            h:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
        end
    end
end

local CONDOR_ACTION = new.action {
    id = "condor/action",
    state = { timer = "u16", orig_x = "u8", hit_cd = "u8", stage = "u8" },
    update = function(me: Object, s: CondorState)
        if me.step_init == 0 then
            me:set_animation(anims.DASH_WINDUP)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, CONDOR_LOOK, "related", 0)
            battle.play_sound(DASH_SOUND)
            s.timer = 0
            s.orig_x = me.panel_x
            s.hit_cd = 0
            s.stage = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.stage == 0 then
            -- ROM 0x080B2FCC `[1] = 0x32` (50 ticks windup for Condor!).
            if s.timer >= 50 then
                s.stage = 1
                s.timer = 0
                me:set_animation(anims.DASH_LAUNCH)
                if me.related1 then
                    me.related1.anim, me.related1.anim_loaded = 1, 0xFF
                end
            end
        elseif s.stage == 1 then
            if s.timer >= 7 then
                s.stage = 2
                s.timer = 0
                -- E3-08: initial cooldown 3t then 2t at 14 px/t reproduces original GBA/LC `[M][1][1][2][1][1]` (double-hit at distance 3).
                s.hit_cd = 3
                me:set_animation(anims.DASH_FLY)
                if me.related1 then
                    me.related1.anim, me.related1.anim_loaded = 2, 0xFF
                end
                battle.play_sound(BURST_SOUND)
                me:set_status("untouchable", true)
                if me.has_collision then
                    me.collision:set_region(nil)
                end
                condor_hit_ahead(me)
                if not field.valid(me.panel_x + me.facing, me.panel_y) or panel_has_obstacle(me.panel_x + me.facing, me.panel_y) then
                    condor_finish_dash(me, s)
                end
            end
        elseif s.stage == 2 then
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0E_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                condor_finish_dash(me, s)
                return
            end
            s.hit_cd -= 1
            if s.hit_cd <= 0 then
                s.hit_cd = 2
                condor_hit_ahead(me)
            end
            local ax = me.panel_x + me.facing
            if not field.valid(ax, me.panel_y) or panel_has_obstacle(ax, me.panel_y) then
                condor_finish_dash(me, s)
                return
            end
        else
            if s.timer >= 4 then
                me.related1 = nil
                me:set_status("untouchable", false)
                me:exit_attack()
            end
        end
    end,
}

local chips: { [string]: Chip } = {
    condor = {
        action = CONDOR_ACTION,
        codes = { "B", "I", "L", "S", "Z" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 3,
        mb = 44,
        damage = 180,
        hit_param = 0,
        lockout = 8,
        flags = { "has_damage", "standard_library", "library" },
    },
}

return chips
