--!strict

local TOTEM_WARP_IN_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 1, palette = 0, steps = 4 }
local TOTEM_WARP_OUT_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 4 }
local TOTEM_BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 }

local anims = require("../lib/anims")
local collision = require("../rules/collision")
local element = require("@exelib/element")
local hitbox = require("../lib/hitbox")
local math_tbl = require("../rules/math")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")
local panels = require("@exelib/panels")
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
local BLAST_SOUND = asset.sound("hit-bomb")
local THROW_SOUND = asset.sound("minibomb-throw")
local SHAKE_MOLE_SPRITE = asset.sprite("shake-mole")
local PRISM_THROW_SPRITE = asset.sprite("prism-throw")
type ActTimer = { timer: number }

-- 11b. Shake1-3 (0x06E..0x070, A6BE `0x080B4154` -> Atk 0x84 `0x080E7924` -> Atk 0x82 `0x080E73C0`, `lockout = 30`):
--      Throws `0c-2f` prism (`40t` arc) to `(x+3*dir, y)`:
--        - If unoccupied solid panel: materializes `04-19` Shakey statue (`pal 0/1/2`, `shadow = "ground"`, class 1),
--          waits 5t (`14-09` anim 1), then sweeps continuously up & down the column in a sine wave (`60/50/40t` period)
--          for 8 panel transitions (`attack_object`, `sparks.heavy`, `hit_mod = 3`, breakable only by Breaking hits!).
--        - If hole or occupied (`0x080E7A60`): `14-02` puff + single `collision.thrown_break` fallback hit!
local SHAKE_INIT_PHASE = { 0xC0_0000, 0x00_0000, 0x40_0000 }

type ShakeDollState = {
    pal: number,
    stage: number,
    wait: number,
    sweeps_left: number,
    life: number,
    phase: number,
    phase_step: number,
}

local SHAKE_DOLL_KIND = new.kind {
    id = "shake/shake-mole",
    pool = "attack",
    state = {
        pal = "u8",
        stage = "u8",
        wait = "u8",
        sweeps_left = "u8",
        life = "u16",
        phase = "i32",
        phase_step = "i32",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: ShakeDollState
            me.visible = true
            local sprite = me.sprite
            sprite:load(SHAKE_MOLE_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = s.pal
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 0xFFFF, 0xFFFF
            s.stage = 0
            s.wait = 5
            s.sweeps_left = 8
            local period = math.max(40, 60 - s.pal * 10)
            s.life = period * 8
            s.phase = SHAKE_INIT_PHASE[me.panel_y] or 0
            s.phase_step = int.tdiv(0x0100_0000, period)
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:set_status("guard", true)
            -- ROM 0x080E7458: row 0x33 (`poison_mask`: Breaking + Object) with Guard active.
            me:setup_collision(collision.poison_mask, collision.hit_by_other_side, 3)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x18_0000), TOTEM_WARP_IN_FX)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            me:hit_spark()
            -- ROM 0x080E746C..0x080AFA68: guarded against non-Breaking, survives Holes and Breaking hits (only eviction destroys early).
            if battle.over() or me.hp == 0 then
                c:set_region(nil)
                me:unreserve_panel(me.future_panel_x, me.future_panel_y)
                obstacle.release_tracking(me)
                obstacle.unregister(me)
                if me.hp == 0 then
                    battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x18_0000), TOTEM_BLAST_FX)
                    battle.play_sound(BLAST_SOUND)
                else
                    battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x18_0000), TOTEM_WARP_OUT_FX)
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if bit32.btest(c.hit_flags, 0x02) then
                me.sprite.white = true
                battle.play_sound(U.hit_sound)
            end
            me.hp = 0xFFFF
            if battle.dimmed() then
                c:present()
                return
            end
            -- Disarm until next panel transition if we hit an enemy body (`0x3E00_0000`) on this panel (`0x080E74B0`).
            if bit32.btest(c.hit_flags, 0x3E00_0000) then
                c:set_region(nil)
            end
            local s = me.state :: ShakeDollState
            s.life -= 1
            if s.life <= 0 then
                c:set_region(nil)
                me:unreserve_panel(me.future_panel_x, me.future_panel_y)
                obstacle.release_tracking(me)
                obstacle.unregister(me)
                battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x18_0000), TOTEM_WARP_OUT_FX)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.stage == 0 then
                s.wait -= 1
                if s.wait <= 0 then
                    me.anim, me.anim_loaded = 1, 0xFF
                    s.stage = 1
                end
            else
                local old_y = me.panel_y
                s.phase = int.i32(s.phase + s.phase_step)
                local idx = bit32.band(bit32.rshift(s.phase, 16), 0xFF)
                local s_val = math_tbl.sine[idx + 1] or 0
                local cx, row2_y = field.center(me.panel_x, 2)
                me.pos = Vec3.new(cx, int.i32(row2_y + int.shl(s_val * 24, 8)), 0)
                local _, ny = field.panel_at(me.pos.x, me.pos.y, me.alliance)
                ny = math.clamp(ny, 1, 3)
                me.panel_y = ny
                me.future_panel_y = ny
                c.panel_x, c.panel_y = me.panel_x, ny
                if ny ~= old_y then
                    c:set_region(regions.single)
                    s.sweeps_left -= 1
                    if s.sweeps_left <= 0 then
                        c:set_region(nil)
                        me:unreserve_panel(me.future_panel_x, me.future_panel_y)
                        obstacle.release_tracking(me)
                        obstacle.unregister(me)
                        battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x18_0000), TOTEM_WARP_OUT_FX)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                end
                field.highlight(me.panel_x, me.panel_y)
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type ShakeThrowState = {
    land_px: number,
    land_py: number,
    ticks: number,
    vz: number,
    pal: number,
}

local SHAKE_SPEED_X = 0x02_E666
local SHAKE_INIT_VZ = 0x02_0666
local SHAKE_GRAVITY = -0x2800

local SHAKE_THROW_KIND = new.kind {
    id = "shake/shake-throw",
    pool = "attack",
    state = { land_px = "i8", land_py = "i8", ticks = "u8", vz = "i32", pal = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: ShakeThrowState
            me.visible = true
            local sprite = me.sprite
            sprite:load(PRISM_THROW_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks = 40
            s.vz = SHAKE_INIT_VZ
            me.vel = Vec3.new(me.facing * SHAKE_SPEED_X, 0, SHAKE_INIT_VZ)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: ShakeThrowState
            local vz = int.i32(s.vz + SHAKE_GRAVITY)
            s.vz = vz
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, math.max(0, int.i32(p.z + vz)))
            s.ticks -= 1
            if s.ticks <= 0 then
                local lx, ly = s.land_px, s.land_py
                if field.valid(lx, ly) then
                    local end_x, end_y = field.center(lx, ly)
                    if field.check(lx, ly, panels.SOLID, panels.OCCUPIED) then
                        local doll = battle.spawn(SHAKE_DOLL_KIND)
                        if doll then
                            doll.panel_x, doll.panel_y = lx, ly
                            doll.alliance, doll.flip = me.alliance, me.flip
                            doll:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            ;(doll.state :: ShakeDollState).pal = s.pal
                            obstacle.register(doll, me.alliance, 1)
                        end
                    else
                        -- ROM 0x080E7A60: `14-02` rising puff + single `collision.breaking` fallback hit (`sparks.heavy`, `hit_mod = 3`)!
                        U.rising_bubble.spawn(Vec3.new(end_x, end_y, 0), 0)
                        battle.hitbox(me, {
                            panel_x = lx,
                            panel_y = ly,
                            element = 0,
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.heavy,
                            target = collision.hits_navis,
                            self_type = collision.breaking,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                    end
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_shake_action(id: string, pal: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.BOMB_THROW)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 7 then
                battle.play_sound(THROW_SOUND)
                local p = me.pos
                local origin = Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
                local o = battle.spawn(SHAKE_THROW_KIND, origin)
                if o then
                    o.panel_x, o.panel_y = me.panel_x, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    local st = o.state :: ShakeThrowState
                    st.land_px = me.panel_x + me.facing * 3
                    st.land_py = me.panel_y
                    st.pal = pal
                end
            elseif s.timer >= 22 then
                me:exit_attack()
            end
        end,
    }
end

local chips: { [string]: Chip } = {
    shake1 = {
        action = make_shake_action("shake1/action", 0),
        codes = { "E", "G", "R", "S", "U" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 0,
        mb = 34,
        damage = 90,
        hit_param = 0,
        lockout = 30,
        flags = { "has_damage", "standard_library", "library" },
    },
    shake2 = {
        action = make_shake_action("shake2/action", 1),
        codes = { "B", "F", "I", "L", "Q" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 1,
        mb = 40,
        damage = 110,
        hit_param = 0,
        lockout = 30,
        flags = { "has_damage", "standard_library", "library" },
    },
    shake3 = {
        action = make_shake_action("shake3/action", 2),
        codes = { "D", "M", "R", "T", "Z" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 2,
        mb = 50,
        damage = 140,
        hit_param = 0,
        lockout = 30,
        flags = { "has_damage", "standard_library", "library" },
    },
}

return chips
