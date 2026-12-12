--!strict
-- Dim03 (AREE 0x080986A8) holds the field for 192 ticks. Act0B replaces
-- the user for the 134 steps of MegaMan anim 16 and its synced arm overlay.
local bullet = require("@exelib/bullet")
local dimming_chips = require("@exelib/dimming")
local regions = require("@exelib/regions")
local shot = require("../../objects/spread_shot")

local BODY = asset.sprite("megaman")
local ARM = new.effect { sprite = asset.sprite("pwr-canon"), anim = 0, palette = 0, steps = 134 }
local CHARGE = asset.sound("pwr-canon-charge")
local FIRE = asset.sound("cannon")
local BEAM = bullet.variant {
    region = regions.square,
    hit_mod = 2,
    hits_while_dimmed = true,
    effect = new.effect { sprite = asset.sprite("sword-spark"), anim = 0, palette = 0, steps = 9 },
}

local controller = new.kind {
    id = "pa/pwr-canon",
    pool = "effect",
    update = dimming_chips.phases {
        name = "PwrCanon",
        effect = function(me: Object)
            local user = me.related1
            if not user or not user.active then
                me.visible = false
                dimming_chips.done(me)
                return
            end
            if me.phase_init == 0 then
                dimming.hide_user(user)
                me.pos = user.pos
                me.sprite:load(BODY)
                me.sprite.palette = me.alliance * 4
                me.sprite:set_flip(me.alliance)
                me.sprite:set_animation(16)
                me.visible = true
                local p = me.pos
                local arm = battle.effect(Vec3.new(p.x, p.y - 0x10000, p.z - 0x10000), ARM, me.alliance)
                if arm then
                    arm.run_while_dimmed = true
                end
                me.phase_init = 4
                me.timer = 0
            elseif me.visible then
                me.sprite:step()
            end
            me.timer += 1
            if me.timer == 26 then
                battle.play_sound(CHARGE)
            elseif me.timer == 81 then
                -- The first frame with flag 0x01 fires Atk16 (0x08071588).
                battle.play_sound(FIRE)
                local x = me.panel_x + me.facing
                if field.valid(x, me.panel_y) then
                    local beam = bullet.fire(shot, me, x, me.panel_y, 0, BEAM, me.element, me.damage)
                    if beam then
                        beam.run_while_dimmed = true
                    end
                end
            elseif me.timer == 135 then
                me.visible = false
                dimming.show_user(user)
            elseif me.timer == 192 then
                dimming_chips.done(me)
            end
        end,
    },
}

return function(user: Object, spec: DimmingChipSpec): Object?
    return dimming_chips.spawn(controller, user, spec)
end
