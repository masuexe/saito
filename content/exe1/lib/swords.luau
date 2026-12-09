--!strict
-- EXE1 sword slash action (`Sword`, `WideSwrd`, `LongSwrd`, `FireSwrd`, `ElecSwrd`, `AquaSwrd`, `B-Sword`).
-- AREE `Act00_Chip03_Sword` (`0x080578CE`) + `Atk03_SwordSlash` (`0x0806FA88`) + `Eff07_SwordOverlay` (`0x0807BF00`):
--   - MegaMan `anim 6` (22f; keyframe 0x01 at 6f -> slash spawns at 8f) -> `anim 7` (7f recovery).
--   - `wide-slash` (`00-79`) spawns at `(user.x + facing*40, user.y, user.z + 8)` (`0x0806FB0E..0x0806FB1A`) for `14`f (`0x0807BF64`).

local attachment = require("@exelib/attachment")
local obj_attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local hitbox = require("./hitbox")
local sparks = require("./sparks")
local anims = require("./anims")

local swords = {}

export type Spec = {
    id: string,
    region: Region,
    element: string?,
    spark: Spark?,
    hilt_sprite: SpriteAsset?,
    slash_sprite: SpriteAsset?,
    slash_anim: number?,
    sound: Sound?,
    lockout: number?,
    rapid: boolean?,
}

local SWORD_SPRITE = asset.sprite("sword")
local WIDE_SLASH = asset.sprite("wide-slash")
local SWORD_SOUND = asset.sound("sword")

local function make_arm_look(sprite: SpriteAsset)
    return attachment.look {
        sprite = sprite,
        palette = 0,
        attach_point = 7,
    }
end

local DEFAULT_ARM_LOOK = make_arm_look(SWORD_SPRITE)

type State = { timer: number, fired: boolean }

local ELEM_NUM = {
    null = 0,
    fire = 1,
    aqua = 2,
    elec = 3,
    wood = 4,
}

function swords.action(spec: Spec): Action
    local arm_look = if spec.hilt_sprite then make_arm_look(spec.hilt_sprite) else DEFAULT_ARM_LOOK
    local fx = new.effect {
        id = spec.id .. "-slash",
        sprite = spec.slash_sprite or WIDE_SLASH,
        anim = spec.slash_anim or 0,
        palette = 0,
        steps = 14,
    }
    local sound = spec.sound or SWORD_SOUND
    local spark = spec.spark or sparks.sword
    local elem_name = spec.element or "null"
    local elem_num = ELEM_NUM[elem_name] or 0
    local lockout = spec.lockout or (if spec.rapid then 2 else 16)
    local swing_ticks = if spec.rapid then 10 else 22
    local recover_ticks = if spec.rapid then 10 else 29
    local hit_tick = if spec.rapid then 4 else 8

    return new.action {
        id = spec.id,
        state = { timer = "u16", fired = "bool" },
        update = function(me: Object, s: State)
            if me.step_init == 0 then
                me:set_animation(anims.sword_swing(me))
                me:set_status("using_action", true)
                attachment.attach(obj_attachment.kind, me, arm_look, "related", { anim = 0 })
                battle.play_sound(sound)
                s.timer = 0
                s.fired = false
                me.step_init = 4
                return
            end
            s.timer += 1
            if not s.fired and s.timer >= hit_tick then
                s.fired = true
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local tx = me.panel_x + me.facing
                local cx, cy = field.center(tx, me.panel_y)
                local cz = int.i32(me.pos.z + 0x08_0000)
                battle.effect(Vec3.new(cx, cy, cz), fx, bit32.bxor(me.alliance, me.flip))
                hitbox.spawn(me, {
                    panel_x = tx,
                    panel_y = me.panel_y,
                    element = elem_num,
                    z = 0,
                    region = spec.region,
                    hit_effect = spark,
                    target = collision.ally_and_obstacle,
                    self_type = collision.slash,
                    damage = damage,
                    hit_mod = 2,
                })
            end
            if not spec.rapid and s.timer == swing_ticks then
                me.related1 = nil
                me:set_animation(7)
            end
            if s.timer >= recover_ticks then
                me.related1 = nil
                me.attack_lockout = lockout
                me:exit_attack()
            end
        end,
    }
end

return swords
