--!strict

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local crsshld_bite = require("../objects/crsshld_bite")
local element = require("@exelib/element")
local SHIELD_SOUND = asset.sound("shield")
local SHIELD_SPRITE = asset.sprite("reflector-shield")
local CRSSHLD_FADE_FX = new.effect { sprite = SHIELD_SPRITE, anim = 7, palette = 0, steps = 7 }

-- =============================================================================
-- 10. CrsShld1-3 (0x068..0x06A): A6BE Fam 0x05 sub 3..5 (`0x080B12D4`) -> Atk 0x44 (`0x080DE380`):
--     26-tick guard stance (`0c-03` anim 6 pal 0/1/2, SFX `0x8C`); on blocking an attack,
--     immediately cleans up shield attachment, spawns `crsshld_bite` (`Atk 0x44`), and exits;
--     on expiring naturally (`0x080B146E`), spawns `0c-03` anim 7 fade-out (`7t`) and waits 6t!
-- =============================================================================
local CRSSHLD_LOOKS = {
    attachment.look { sprite = SHIELD_SPRITE, palette = 0 },
    attachment.look { sprite = SHIELD_SPRITE, palette = 1 },
    attachment.look { sprite = SHIELD_SPRITE, palette = 2 },
}

type CrsState = { timer: number, stage: number }

local function make_crsshld_action(id: string, pal_idx: number): Action
    return new.action {
        id = id,
        state = { timer = "u16", stage = "u8" },
        update = function(me: Object, s: CrsState)
            if me.step_init == 0 then
                me:set_animation(anims.idle(me))
                me:set_status("guard", true)
                me:set_status("using_action", true)
                attachment.attach(me, CRSSHLD_LOOKS[pal_idx] or CRSSHLD_LOOKS[1], "related", 6)
                s.timer = 0
                s.stage = 0
                battle.play_sound(SHIELD_SOUND)
                me.step_init = 4
                return
            end
            if s.stage == 0 then
                if me.collision.guard_dirs ~= 0 then
                    local dmg_word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    crsshld_bite.spawn(me, dmg_word, pal_idx - 1)
                    me.related1 = nil
                    s.stage = 1
                    s.timer = 1
                    return
                end
                s.timer += 1
                if s.timer >= 26 then
                    me.related1 = nil
                    me:set_status("guard", false)
                    battle.effect(me.pos, CRSSHLD_FADE_FX, me.alliance, pal_idx - 1)
                    s.stage = 1
                    s.timer = 6
                end
            else
                s.timer -= 1
                if s.timer <= 0 then
                    me:exit_attack()
                end
            end
        end,
    }
end

local chips: { [string]: Chip } = {
    crsshld1 = {
        action = make_crsshld_action("crsshld1/action", 1),
        codes = { "A", "C", "H", "L", "P", "*" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 0,
        mb = 25,
        damage = 160,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "standard_library", "library" },
    },
    crsshld2 = {
        action = make_crsshld_action("crsshld2/action", 2),
        codes = { "B", "C", "L", "S", "T" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 1,
        mb = 33,
        damage = 210,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "standard_library", "library" },
    },
    crsshld3 = {
        action = make_crsshld_action("crsshld3/action", 3),
        codes = { "C", "E", "L", "N", "R" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 2,
        mb = 41,
        damage = 260,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "standard_library", "library" },
    },
}

return chips
