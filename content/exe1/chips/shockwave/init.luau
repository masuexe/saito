--!strict
-- Act00_Chip08_Wave (AREE 0x08057C7E). The wave starts on the countdown,
-- four frames after animation 12's cue.
local attachment = require("@exelib/attachment")
local obj_attachment = require("../objects/attachment")
local wave = require("../lib/shockwave")
local ARM = attachment.look { sprite = asset.sprite("wave-arm"), palette = 0 }

local function make(id: string, codes: { string }, rarity: number, damage: number, delay: number): ChipSpec
    return {
        codes = codes,
        element = "null",
        family = "null",
        class = "standard",
        rarity = rarity,
        mb = 0,
        damage = damage,
        hit_param = 0,
        lockout = 60,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = new.action {
            id = id,
            state = { timer = "u8" },
            update = function(me: Object, s: { timer: number })
                if me.step_init == 0 then
                    me:set_animation(12)
                    me:set_status("using_action", true)
                    attachment.attach(obj_attachment.kind, me, ARM, "related", { anim = 0 })
                    s.timer = 0
                    me.step_init = 4
                    return
                end
                s.timer += 1
                if s.timer == 20 then
                    local power = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    wave.spawn(me.alliance, me.panel_x + me.facing, me.panel_y, power, delay, false)
                elseif s.timer == 32 then
                    me:set_animation(13)
                    local arm = me.related1
                    if arm then
                        arm:set_animation(1)
                    end
                elseif s.timer == 37 then
                    me.related1 = nil
                    me:exit_attack()
                end
            end,
        },
    }
end

return {
    shokwave = make("shokwave", { "C", "K", "L", "N", "P" }, 0, 60, 15),
    soniwave = make("soniwave", { "C", "D", "J", "M", "S" }, 1, 80, 10),
    dynawave = make("dynawave", { "C", "E", "M", "S", "R" }, 2, 100, 6),
}
