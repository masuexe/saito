--!strict

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local element = require("@exelib/element")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")
local U = {
    air_gust = require("../objects/air_gust"),
    rising_bubble = require("../objects/rising_bubble"),
    team_shot_puff_fx = new.effect { sprite = asset.sprite("immobilized"), anim = 2, palette = 0, steps = 4 },
    fireratn_die_fx = new.effect { sprite = asset.sprite("immobilized"), anim = 4, palette = 0, steps = 4 },
    hit_sound = asset.sound("hit"), -- A6BE 0x6F
    cannon_sound = asset.sound("cannon"), -- A6BE 0x74
    damage_bonus_sound = asset.sound("damage-bonus"), -- A6BE 0xED
    team_shot_sprite = asset.sprite("team-shot"),
    rockarm_immobilize = { statuses.immobilize_30, statuses.immobilize_60, statuses.immobilize } :: { Status },
}
local WIND_SOUND = asset.sound("nrthwind")
local TWISTER_SOUND = asset.sound("twister") -- A6BE 0xC9
local TORNADO_SPRITE = asset.sprite("tornado")
local WAVE_ARM_SPRITE = asset.sprite("wave")

-- =============================================================================
-- 7. AirStrm1-3 (0x032..0x034): A6BE Fam 0x31 (`0x080B3CB4`, `lockout = 60`):
--    - Weapon attachment: `0c-32` (`wave`) pal 0/1/2 (`anim 0` in Phase 1, `anim 1` in Phase 2).
--    - Phase 1 (100/80/60t): SFX `0xEF` once at start; every 12t cycling rows 3,2,1 spawns `10-0f`
--      suction gust (`Atk 0x1E` `0x080D9078`) at back-most enemy panel on row, blowing BACKWARD toward
--      user (`-10 px/t`), stripping barriers (`wind_strip`), pulling enemies 1 panel forward, and turning
--      into a 50-dmg brown Sand-gust (`pal 1`) if crossing a `"sand"` panel!
--    - Phase 2 (50t): after 20t windup, spawns 3 stationary Tornadoes (`Atk 0x59` `0x080E11F8`, `0c-1a`
--      pal 1 [or pal 2 on sand], 30t life, re-arming every 10t -> up to 3 Null hits, `hit_mod = 1`, SFX `0xC9`)
--      10t apart on front-most enemy column of all 3 rows in shuffled order!
-- =============================================================================
local AIRSTRM_LOOKS = {
    attachment.look { sprite = WAVE_ARM_SPRITE, palette = 0 },
    attachment.look { sprite = WAVE_ARM_SPRITE, palette = 1 },
    attachment.look { sprite = WAVE_ARM_SPRITE, palette = 2 },
}

local function panel_has_obstacle(x: number, y: number): boolean
    for _, obj in field.all_objects() do
        if obj.active and obj.panel_x == x and obj.panel_y == y and obstacle.present(obj) then
            return true
        end
    end
    return false
end

local function airstrm_front_enemy_x(side: number, row: number): number?
    local start_x = if side == 0 then 1 else 6
    local end_x = if side == 0 then 6 else 1
    local step_x = if side == 0 then 1 else -1
    for x = start_x, end_x, step_x do
        local p = field.panel(x, row)
        if p and p.alliance ~= side then
            return x
        end
    end
    return nil
end

local function airstrm_gust_start_x(side: number, row: number): number?
    -- ROM 0x080B4900..0x080B4948: jump directly to front-most enemy panel, abort if blocked by obstacle, scan outward!
    local front_x = airstrm_front_enemy_x(side, row)
    if front_x == nil or panel_has_obstacle(front_x, row) then
        return nil
    end
    local dir = if side == 0 then 1 else -1
    local x = front_x
    local last_enemy_x = front_x
    while field.valid(x, row) do
        if panel_has_obstacle(x, row) then
            break
        end
        local p = field.panel(x, row)
        if p and p.alliance ~= side then
            last_enemy_x = x
        end
        x += dir
    end
    return last_enemy_x
end

type AirTornadoState = { life: number, rearm_cd: number, is_sand: boolean, hit_once: boolean }

local AIRSTRM_TORNADO_KIND = new.kind {
    id = "airstrm/airstrm-tornado",
    pool = "attack",
    state = { life = "u8", rearm_cd = "u8", is_sand = "bool", hit_once = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(TORNADO_SPRITE)
            sprite.shadow = "with_sprite"
            -- ROM 0x080E128A: checks Sand (`0x200`) WITHOUT clearing the Sand panel!
            local cp = field.panel(me.panel_x, me.panel_y)
            local is_sand = cp ~= nil and cp.kind == "sand"
            sprite.palette = if is_sand then 2 else 1
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.element = 0 -- Null (ROM 0x080E1266)
            local s = me.state :: AirTornadoState
            s.life = 30
            s.rearm_cd = 10
            s.is_sand = is_sand
            s.hit_once = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 1)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(TWISTER_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or battle.dimmed() then
                if battle.over() then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                c:present()
                return
            end
            local s = me.state :: AirTornadoState
            -- ROM 0x080E139C: non-Sand tornado hits once and NEVER re-arms; Sand tornado re-arms every 10t for 30t!
            if c.hit_flags ~= 0 then
                c:set_region(nil)
                if not s.hit_once then
                    s.hit_once = true
                    s.life = 30
                end
            end
            s.life -= 1
            if s.life <= 0 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.is_sand then
                s.rearm_cd -= 1
                if s.rearm_cd <= 0 then
                    s.rearm_cd = 10
                    c:set_region(regions.single)
                end
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type AirStrmState = { timer: number, phase: number, gust_row: number, rows: { number }, fired: number }

local function make_airstrm_action(id: string, tier: number, phase1_dur: number): Action
    return new.action {
        id = id,
        state = { timer = "u16", phase = "u8", gust_row = "u8", rows = "u8[3]", fired = "u8" },
        update = function(me: Object, s: AirStrmState)
            if me.step_init == 0 then
                me:set_animation(anims.FLAMETHROWER)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, AIRSTRM_LOOKS[tier] or AIRSTRM_LOOKS[1], "related", 0)
                battle.play_sound(WIND_SOUND)
                s.timer = 0
                s.phase = 0
                s.gust_row = 3
                s.fired = 0
                local r = { 1, 2, 3 }
                for i = 3, 2, -1 do
                    local j = (battle.rng_positive() % i) + 1
                    r[i], r[j] = r[j], r[i]
                end
                s.rows[1], s.rows[2], s.rows[3] = r[1], r[2], r[3]
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.phase == 0 then
                -- Phase 1: suction wind gusts every 12t cycling rows 3,2,1 from back-most enemy panel inward!
                if s.timer % 12 == 1 then
                    local gx = airstrm_gust_start_x(me.alliance, s.gust_row)
                    if gx ~= nil then
                        U.air_gust.spawn(gx, s.gust_row, me.alliance, me.flip, true, false)
                    end
                    s.gust_row = if s.gust_row <= 1 then 3 else (s.gust_row - 1)
                end
                if s.timer >= phase1_dur then
                    s.phase = 1
                    s.timer = 0
                    if me.related1 then
                        me.related1.anim, me.related1.anim_loaded = 1, 0xFF
                    end
                end
            else
                -- Phase 2 (`0x080B3D66`): 20t windup, then 3 stationary Tornadoes 10t apart on front-most enemy column!
                if s.fired < 3 and (s.timer == 20 or s.timer == 30 or s.timer == 40) then
                    s.fired += 1
                    local row = s.rows[s.fired]
                    local tx = airstrm_front_enemy_x(me.alliance, row)
                    if tx ~= nil and field.valid(tx, row) then
                        local t = battle.spawn(AIRSTRM_TORNADO_KIND)
                        if t then
                            t.panel_x, t.panel_y = tx, row
                            t.alliance, t.flip = me.alliance, me.flip
                            t.element = 0
                            t:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        end
                    end
                end
                if s.timer >= 50 then
                    me.related1 = nil
                    me:exit_attack()
                end
            end
        end,
    }
end

local chips: { [string]: Chip } = {
    airstrm1 = {
        action = make_airstrm_action("airstrm1/action", 1, 100),
        codes = { "A", "F", "H", "O", "S" },
        element = "null",
        family = "wind",
        class = "standard",
        rarity = 0,
        mb = 26,
        damage = 50,
        hit_param = 0,
        lockout = 60,
        flags = { "has_damage", "standard_library", "library" },
    },
    airstrm2 = {
        action = make_airstrm_action("airstrm2/action", 2, 80),
        codes = { "C", "G", "H", "M", "W" },
        element = "null",
        family = "wind",
        class = "standard",
        rarity = 1,
        mb = 35,
        damage = 60,
        hit_param = 0,
        lockout = 60,
        flags = { "has_damage", "standard_library", "library" },
    },
    airstrm3 = {
        action = make_airstrm_action("airstrm3/action", 3, 60),
        codes = { "A", "G", "I", "N", "V" },
        element = "null",
        family = "wind",
        class = "standard",
        rarity = 2,
        mb = 44,
        damage = 70,
        hit_param = 0,
        lockout = 60,
        flags = { "has_damage", "standard_library", "library" },
    },
}

return chips
