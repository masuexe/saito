--!strict
-- Act00_Chip05_Spread (AREE 0x08057AA8), Atk0C and Atk13.
local bullet = require("@exelib/bullet")
local regions = require("@exelib/regions")
local shot = require("../objects/spread_shot")

local FIRE = asset.sound("spreader")
local MUZZLE = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 1, steps = 7 }
local BURST = new.effect { sprite = asset.sprite("charge-spark"), anim = 0, palette = 0, steps = 12 }
local BUBBLE = new.effect { sprite = asset.sprite("bubbler-burst"), anim = 0, palette = 0, steps = 46 }
local FLAME = new.effect { sprite = asset.sprite("heater-burst"), anim = 0, palette = 0, steps = 36 }

local function make(id: string, codes: { string }, rarity: number, damage: number, element: ElementName, burst: BulletVariant): ChipSpec
    local variant = bullet.variant(burst)
    return {
        codes = codes,
        element = element,
        family = element,
        class = "standard",
        rarity = rarity,
        mb = 0,
        damage = damage,
        hit_param = 0,
        lockout = 30,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = new.action {
            id = id,
            state = { timer = "u8" },
            update = function(me: Object, s: { timer: number })
                if me.step_init == 0 then
                    me:set_animation(4)
                    me:set_status("using_action", true)
                    battle.effect(me.pos, MUZZLE, me.alliance)
                    battle.play_sound(FIRE)
                    me.step_init = 4
                    s.timer = 0
                    return
                end
                s.timer += 1
                if s.timer == 2 then
                    local x = me.panel_x + me.facing
                    if field.valid(x, me.panel_y) then
                        local power = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                        bullet.fire(shot, me, x, me.panel_y, 0, variant, me.attack_element, power)
                    end
                elseif s.timer == 32 then
                    me:exit_attack()
                end
            end,
        },
    }
end

-- Shotgun and CrossGun include their secondary panels in the same one-tick
-- hit as the center. A square burst never damages the center twice.
return {
    shotgun = make("shotgun", { "K", "M", "N", "Q", "R" }, 0, 30, "null", {
        region = regions.long, hit_mod = 2, effect = BURST,
    }),
    crossgun = make("crossgun", { "C", "E", "F", "J", "K" }, 0, 30, "null", {
        region = regions.x, hit_mod = 2, effect = BURST,
    }),
    spreader = make("spreader", { "H", "I", "J", "K", "L" }, 1, 30, "null", {
        region = regions.square, hit_mod = 2, effect = BURST,
    }),
    bubbler = make("bubbler", { "A", "K", "L", "P", "S" }, 0, 50, "aqua", {
        region = regions.square, hit_mod = 2, effect = BUBBLE, sound = asset.sound("bubbler-burst"),
    }),
    heater = make("heater", { "C", "F", "G", "K", "O" }, 1, 70, "fire", {
        region = regions.square, hit_mod = 2, effect = FLAME, sound = asset.sound("heater-burst"),
    }),
}
