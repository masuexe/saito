--!strict
-- EXE1 vertical-slice Program Advances (`CodedSequence`, scanned longest-first 5 -> 4 -> 3):
--   - `z-canon1` (0x0CA): Cannon A-B-C / B-C-D / C-D-E (rapid Cannon fire while invulnerable)
--   - `o-canon1` (0x0D4): Cannon A-B-C-D-E (extended rapid Cannon fire while invulnerable)
--   - `b-sword`  (0x0DF): Sword S + WideSwrd S + LongSwrd S (rapid Sword slash while invulnerable)

local attachment = require("@exelib/attachment")
local cannon_lib = require("../lib/cannon")
local projectile = require("../lib/projectile")
local effects = require("../lib/effects")
local obj_attachment = require("../objects/attachment")
local regions = require("@exelib/regions")
local collision = require("../rules/collision")
local hitbox = require("../lib/hitbox")
local sparks = require("../lib/sparks")
local anims = require("../lib/anims")

local cannon_chip = require("./cannon")
local sword_chips = require("./sword")

local CANNON_SOUND = asset.sound("cannon")
local SWORD_SOUND = asset.sound("sword")
local SWORD_SPRITE = asset.sprite("sword")
local WIDE_SLASH = asset.sprite("wide-slash")

type PaState = { timer: number, shots: number }

local function rapid_cannon_action(id: string, duration_ticks: number): Action
    return new.action {
        id = id,
        state = { timer = "u16", shots = "u8" },
        update = function(me: Object, s: PaState)
            if me.step_init == 0 then
                me:set_animation(anims.cannon_raise(me))
                me:set_status("using_action", true)
                me:set_status("invulnerable", true)
                attachment.attach(obj_attachment.kind, me, cannon_lib.arm_look, "related", { anim = 0 })
                battle.effect(me.pos, effects.muzzle_flash, me.alliance)
                s.timer = 0
                s.shots = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if (s.timer - 1) % 10 == 0 and s.timer <= duration_ticks then
                local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                projectile.spawn(me, me.panel_x + me.facing, me.panel_y, {
                    variant = projectile.variants.cannon,
                    damage = word,
                    z = int.i32(me.pos.z + 0x18_0000),
                })
                battle.play_sound(CANNON_SOUND)
                s.shots += 1
            end
            if s.timer >= duration_ticks + 10 then
                me:set_status("invulnerable", false)
                me.related1 = nil
                me:set_animation(anims.idle(me))
                me.attack_lockout = 16
                me:exit_attack()
            end
        end,
    }
end

local ARM_LOOK = attachment.look {
    sprite = SWORD_SPRITE,
    palette = 0,
    attach_point = 7,
}

local bsword_fx = new.effect {
    id = "b-sword-slash",
    sprite = WIDE_SLASH,
    anim = 0,
    palette = 0,
    steps = 14,
}

local function rapid_sword_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16", shots = "u8" },
        update = function(me: Object, s: PaState)
            if me.step_init == 0 then
                me:set_animation(anims.sword_swing(me))
                me:set_status("using_action", true)
                me:set_status("invulnerable", true)
                attachment.attach(obj_attachment.kind, me, ARM_LOOK, "related", { anim = 0 })
                s.timer = 0
                s.shots = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if (s.timer - 1) % 12 == 0 and s.shots < 5 then
                local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local tx = me.panel_x + me.facing
                local cx, cy = field.center(tx, me.panel_y)
                local cz = int.i32(me.pos.z + 0x08_0000)
                battle.effect(Vec3.new(cx, cy, cz), bsword_fx, bit32.bxor(me.alliance, me.flip))
                hitbox.spawn(me, {
                    panel_x = tx,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.sword,
                    target = collision.ally_and_obstacle,
                    self_type = collision.slash,
                    damage = word,
                    hit_mod = 2,
                })
                battle.play_sound(SWORD_SOUND)
                s.shots += 1
            end
            if s.timer >= 66 then
                me:set_status("invulnerable", false)
                me.related1 = nil
                me:set_animation(anims.idle(me))
                me.attack_lockout = 16
                me:exit_attack()
            end
        end,
    }
end

local cannon = cannon_chip.cannon
local sword = sword_chips.sword
local wideswrd = sword_chips.wideswrd
local longswrd = sword_chips.longswrd

return {
    ["z-canon1"] = {
        codes = {},
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 0,
        damage = 40,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = rapid_cannon_action("z-canon1", 90),
        program_advances = {
            { order = 1, coded_sequence = { { chip = cannon, code = "A" }, { chip = cannon, code = "B" }, { chip = cannon, code = "C" } } },
            { order = 2, coded_sequence = { { chip = cannon, code = "B" }, { chip = cannon, code = "C" }, { chip = cannon, code = "D" } } },
            { order = 3, coded_sequence = { { chip = cannon, code = "C" }, { chip = cannon, code = "D" }, { chip = cannon, code = "E" } } },
        },
    } :: ChipSpec,
    ["o-canon1"] = {
        codes = {},
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 0,
        damage = 40,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = rapid_cannon_action("o-canon1", 150),
        program_advances = {
            {
                order = 4,
                coded_sequence = {
                    { chip = cannon, code = "A" },
                    { chip = cannon, code = "B" },
                    { chip = cannon, code = "C" },
                    { chip = cannon, code = "D" },
                    { chip = cannon, code = "E" },
                },
            },
        },
    } :: ChipSpec,
    ["b-sword"] = {
        codes = {},
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 0,
        damage = 80,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = rapid_sword_action("b-sword"),
        program_advances = {
            { order = 5, coded_sequence = { { chip = sword, code = "S" }, { chip = wideswrd, code = "S" }, { chip = longswrd, code = "S" } } },
        },
    } :: ChipSpec,
}
