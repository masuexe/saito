--!strict
-- the user for the 134 steps of MegaMan anim 16 and its synced arm overlay.
local dimming_chips = require("@exelib/dimming")
local regions = require("@exelib/regions")
local collision = require("../../rules/collision")
local hitbox = require("../../lib/hitbox")
local sparks = require("../../lib/sparks")
local strike = require("../../lib/strike")

local BODY = asset.sprite("megaman")
local SS_BODY = asset.sprite("ssrockman")
local ARM = new.effect { sprite = asset.sprite("pwr-canon"), anim = 0, palette = 0, steps = 134 }
local CHARGE = asset.sound("pwr-canon-charge")
local FIRE = asset.sound("cannon")
local BEAM = new.effect { sprite = asset.sprite("sword-spark"), anim = 0, palette = 0, steps = 9 }

local controller = new.kind {
    id = "pa/pwr-canon",
    pool = "effect",
    state = { hit = "bool" },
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
                -- B6XJ OV9 0x021BABAC -> OV0 0x0206F3C0: swap EXE vs SS MegaMan sprite by active form.
                local is_exe = battle.navi(me.alliance).form.base
                me.sprite:load(if is_exe then BODY else SS_BODY)
                me.sprite.shadow = "ground"
                me.sprite.palette = if is_exe then me.alliance * 4 else 0
                me.sprite:set_flip(me.alliance)
                me.sprite:set_animation(16)
                me.visible = true
                local p = me.pos
                local arm = battle.effect(Vec3.new(p.x, p.y + 0x1_0000, p.z + 0x1_0000), ARM, me.alliance)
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
                battle.play_sound(FIRE)
            elseif me.timer == 135 then
                me.visible = false
                dimming.show_user(user)
            elseif me.timer == 192 then
                dimming_chips.done(me)
            end
            -- Atk16 scans one panel per frame and bursts the frame
            -- after contact. OV9 0x021AA21A hits during dimming.
            if me.timer >= 82 and me.timer <= 86 and not me.state.hit then
                local x, y = me.panel_x + (me.timer - 81) * me.facing, me.panel_y
                if field.valid(x, y) and strike.occupied(x, y) then
                    me.state.hit = true
                    for dx = -1, 1 do
                        for dy = -1, 1 do
                            local px, py = x + dx, y + dy
                            if field.valid(px, py) then
                                strike.shake(me, px, py)
                                local cx, cy = field.center(px, py)
                                local fx = battle.effect(Vec3.new(cx, cy, 0), BEAM, me.alliance)
                                if fx then
                                    fx.run_while_dimmed = true
                                end
                            end
                        end
                    end
                    hitbox.dim(me, {
                        panel_x = x, panel_y = y, z = 0, region = regions.square,
                        element = 0, hit_effect = sparks.plain,
                        target = collision.ally_and_obstacle, self_type = collision.attack,
                        damage = me.damage, hit_mod = 2,
                    })
                end
            end
        end,
    },
}

return function(user: Object, spec: DimmingChipSpec): Object?
    return dimming_chips.spawn(controller, user, spec)
end
