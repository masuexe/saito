--!strict
-- EXE1 sword slash action, including Muramasa and the three-panel blades.
-- AREE `Act00_Chip03_Sword` (`0x080578CE`) + `Atk03_SwordSlash` (`0x0806FA88`) + `Eff07_SwordOverlay` (`0x0807BF00`):
--   - MegaMan `anim 6` (22f; keyframe 0x01 at 6f -> slash spawns at 7f) -> `anim 7` (7f recovery).
--   - `wide-slash` (`00-79`) spawns at `(user.x + facing*40, user.y, user.z + 8)` (`0x0806FB0E..0x0806FB1A`) for `12`f or `15`f per Eff07_OverlayCfg (`0x0807BED8`).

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
    slash_palette: number?,
    lost_hp: boolean?,
    sound: Sound?,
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
        palette = spec.slash_palette or 0,
        steps = if spec.slash_anim == 2 then 12 else 15,
    }
    local sound = spec.sound or SWORD_SOUND
    local spark = spec.spark or sparks.sword
    local elem_name = spec.element or "null"
    local elem_num = ELEM_NUM[elem_name] or 0

    return new.action {
        id = spec.id,
        state = { timer = "u16", fired = "bool" },
        update = function(me: Object, s: State)
            if me.step_init == 0 then
                me:set_animation(anims.sword_swing(me))
                -- Act00 samples Muramasa damage here, after any HP change since Custom.
                if spec.lost_hp then
                    me.attack_damage = math.max(0, me.max_hp - me.hp)
                end
                me:set_status("using_action", true)
                attachment.attach(obj_attachment.kind, me, arm_look, "related", { anim = 0 })
                battle.play_sound(sound)
                s.timer = 0
                s.fired = false
                me.step_init = 4
                return
            end
            s.timer += 1
            if not s.fired and s.timer >= 7 then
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
            if s.timer == 22 then
                me.related1 = nil
                me:set_animation(7)
            end
            if s.timer >= 29 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

return swords
