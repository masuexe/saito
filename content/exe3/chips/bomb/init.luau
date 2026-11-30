--!strict
-- EXE3 Bombs: MiniBomb, SnglBomb, DublBomb, TrplBomb, CannBall (compat/chips.toml IDs 0x014..0x018).
-- Verified against A6BE Family 7 (`0x080B15C0`):
--   - Throw counts (`0x080B1604`): Mini=1, Sngl=1, Dubl=2, Trpl=3, CannBall=1.
--   - Blast regions (`0x080D61C0`): Mini=`single` (0x01); Sngl/Dubl/Trpl=`wide` (0x04, 3 vertical panels!).
--   - Bomb #3 (`0x080D6078`): `collision.attack`, `hit_mod = 0` (so DublBomb 2x50 and TrplBomb 3x50 multi-hit!), pal 0.
--   - CannBall (`sub=4`, Atk #5 `0x080D6394`): ballistic `10-2d` (NO held bomb in hand), `collision.thrown_break`,
--     `hit_mod = 3`, calls `field.break_panel` on solid landing (breaks unoccupied / cracks occupied!), SFX `0x77`/`0x7B`.

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local bombs = require("../lib/bombs")
local collision = require("../rules/collision")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local CANNBALL_SPRITE = asset.sprite("cannball")
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local THROW_SOUND = asset.sound("minibomb-throw")
local CRACK_SOUND = asset.sound("panel-crack")

local function bomb_variant(region: Region): BombVariant
    return bombs.variant {
        collision = {
            is = collision.attack,
            hits = collision.hits_navis,
        },
        hit_mod = 0,
        palette = 0,
        anim = 1,
        blast = region,
    }
end

local MINI = bomb_variant(regions.single)
local WIDE = bomb_variant(regions.wide)

-- Multi-throw action matching A6BE `0x080B15C0` + `0x080D60EC`:
--   - `00-00` anim `0x22` (22t), counter window 7t, `0c-02` anim 0 held attachment (9t).
--   - SFX `0x77` at tick 7 (`0x080B161C`); bomb releases when `0c-02` anim 0 ends at tick 9 (`0x080D60EE`)
--     from `(pos.x + me.facing * 4px, pos.y, pos.z + 48px)` (`0x080D6100..0x080D6118`), flying 40t to `x + 3*facing`.
type MultiBombState = { timer: number, thrown: number }

local function multi_bomb_action(id: string, variant: BombVariant, count: number): Action
    local thrower = bombs.thrower(variant)
    return new.action {
        id = id,
        state = { timer = "u16", thrown = "u8" },
        update = function(me: Object, s: MultiBombState)
            if me.step_init == 0 then
                me:set_animation(anims.BOMB_THROW)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, bombs.held, "related", 0)
                s.timer = 0
                s.thrown = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 7 then
                battle.play_sound(THROW_SOUND)
            elseif s.timer == 9 then
                me.related1 = nil
                local p = me.pos
                local origin = Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                thrower.throw(me, origin, damage)
                s.thrown += 1
            elseif s.timer >= 22 then
                if s.thrown < count then
                    me:set_animation(anims.BOMB_THROW)
                    attachment.attach(me, bombs.held, "related", 0)
                    s.timer = 0
                else
                    me.related1 = nil
                    me:exit_attack()
                end
            end
        end,
    }
end

-- =============================================================================
-- CannBall (0x018): A6BE AttackObj #5 (`0x080D6394`, sprite `10-2d` pal 0).
-- Continuous 16.16 ballistic arc (`vel.x = facing * 0x2C000`, `vel.z = 0x272EF`, `grav = -0x2800`,
-- 45 ticks from `pos.x - facing * 4px`, `pos.z + 48px` to un-clamped `(x + 3*facing, y)`),
-- breaking unoccupied / cracking occupied solid target panel on impact!
-- =============================================================================
local BALL_SPEED_X = 0x02_C000
local BALL_INIT_VZ = 0x02_72EF
local BALL_GRAVITY = -0x2800
local BALL_FLIGHT_TICKS = 45

type CannBallState = {
    land_px: number,
    land_py: number,
    ticks_left: number,
    vz: number,
}

local CANNBALL_KIND = new.kind {
    id = "bomb/cannball",
    pool = "attack",
    state = {
        land_px = "i8",
        land_py = "i8",
        ticks_left = "u8",
        vz = "i32",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: CannBallState
            me.visible = true
            local sprite = me.sprite
            sprite:load(CANNBALL_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = 0
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks_left = BALL_FLIGHT_TICKS
            s.vz = BALL_INIT_VZ
            me.vel = Vec3.new(me.facing * BALL_SPEED_X, 0, BALL_INIT_VZ)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() or battle.dimmed() then
                if battle.over() then
                    me.visible = false
                    me:set_lifecycle("destroy")
                end
                return
            end
            local s = me.state :: CannBallState
            s.ticks_left -= 1
            if s.ticks_left > 0 then
                local vz = int.i32(s.vz + BALL_GRAVITY)
                s.vz = vz
                local p = me.pos
                local nz = int.i32(p.z + vz)
                if nz > 0 then
                    me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, nz)
                    me:update_sprite()
                    return
                end
            end
            local lx, ly = s.land_px, s.land_py
            local end_x = (40 * lx - 140) * 0x10000
            local end_y = (24 * ly - 20) * 0x10000
            me.pos = Vec3.new(end_x, end_y, 0)
            if field.valid(lx, ly) and field.solid(lx, ly) then
                battle.hitbox(me, {
                    panel_x = lx,
                    panel_y = ly,
                    element = 0,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.breaking,
                    target = collision.hits_navis,
                    self_type = collision.thrown_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                -- ROM 0x080D6550 -> 0x0800B64C: breaks unoccupied panel, cracks occupied panel!
                field.break_panel(lx, ly, nil)
                battle.play_sound(CRACK_SOUND)
            end
            battle.effect(Vec3.new(end_x, end_y, 0), PUFF_FX)
            me.visible = false
            me:set_lifecycle("destroy")
        else
            me:destroy()
        end
    end,
}

type CannBallActState = { timer: number }

local CANNBALL_ACTION = new.action {
    id = "cannball/action",
    state = { timer = "u16" },
    update = function(me: Object, s: CannBallActState)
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
            local origin = Vec3.new(int.i32(p.x - me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
            local cb = battle.spawn(CANNBALL_KIND, origin)
            if cb then
                cb.panel_x, cb.panel_y = me.panel_x, me.panel_y
                cb.alliance, cb.flip = me.alliance, me.flip
                cb:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                local cbs = cb.state :: CannBallState
                cbs.land_px = me.panel_x + me.facing * 3
                cbs.land_py = me.panel_y
            end
        elseif s.timer >= 22 then
            me:exit_attack()
        end
    end,
}

local minibomb: Chip = {
    action = multi_bomb_action("minibomb/action", MINI, 1),
    codes = { "B", "G", "L", "O", "S", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 6,
    damage = 50,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local snglbomb: Chip = {
    action = multi_bomb_action("snglbomb/action", WIDE, 1),
    codes = { "D", "F", "H", "J", "T", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 12,
    damage = 50,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local dublbomb: Chip = {
    action = multi_bomb_action("dublbomb/action", WIDE, 2),
    codes = { "A", "C", "H", "K", "Q", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 50,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local trplbomb: Chip = {
    action = multi_bomb_action("trplbomb/action", WIDE, 3),
    codes = { "E", "I", "N", "P", "W" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 36,
    damage = 50,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local cannball: Chip = {
    action = CANNBALL_ACTION,
    codes = { "A", "D", "F", "L", "P", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 2,
    mb = 33,
    damage = 160,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

return {
    minibomb = minibomb,
    snglbomb = snglbomb,
    dublbomb = dublbomb,
    trplbomb = trplbomb,
    cannball = cannball,
}
