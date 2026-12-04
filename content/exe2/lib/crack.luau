--!strict
-- EXE2's PanlOut1 and PanlOut3 (AE2E `ChipAct0B` `0x08086DC6`):
--   - Attaches `"0c-06"` (pickaxe `anim 0` swing -> `anim 1` retract, `0x08086E10` / `0x08086EC8`).
--   - Strikes with `Eff00[0x0D]` (`14-02:a8`), breaks unoccupied solid panels with `Eff00[0x02]` (`14-01:a1`) + SFX `0x7B`.

local anims = require("./anims")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local regions = require("@exelib/regions")
local sparks = require("./sparks")

local panlout_tool = attachment.look { sprite = asset.sprite("life-sword"), palette = 0 } -- AE2E `0x08086E10`: `"0c-06"` pickaxe
local BREAK_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 } -- AE2E `0x08086E7C`: `Eff00[0x02]`
local BREAK_SOUND = asset.sound("panel-crack") -- AE2E `0x08086E8E`: SFX `0x7B`

local crack = {}

crack.ahead = { { 0, 0 } }
crack.column = { { 0, 0 }, { 0, -1 }, { 0, 1 } }

local SWING, HOLD, RETRACT = 0x0, 0x4, 0x8
local STRIKE_TICKS = 16
local HOLD_TICKS = 16
local RETRACT_TICKS = 5

export type CrackSpec = {
    id: string,
    panels: { { number } },
}

type State = { timer: number }

function crack.action(spec: CrackSpec): Action
    local panels = spec.panels
    return new.action {
        id = spec.id,
        state = { timer = "u16" },
        args = { panels = panels },
        update = function(me: Object, s: State)
            local step = me.step
            if step == SWING then
                if me.step_init == 0 then
                    me:set_animation(anims.PANLOUT)
                    me:open_counter_window()
                    attachment.attach(me, panlout_tool, "related", 0)
                    me:set_status("using_action", true)
                    s.timer = 0
                    me.step_init = 4
                end
                s.timer += 1
                if s.timer >= STRIKE_TICKS then
                    local dir = me.facing
                    local base_x, base_y = me.panel_x + dir, me.panel_y
                    local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    local damage = bit32.band(word, 0xFFFF)
                    local stamina = bit32.rshift(word, 16)
                    local broke_any = false
                    for _, p in panels do
                        local px, py = base_x + dir * p[1], base_y + p[2]
                        if field.valid(px, py) and field.solid(px, py) then
                            battle.hitbox(me, {
                                panel_x = px,
                                panel_y = py,
                                element = me.attack_element,
                                z = 0,
                                region = regions.single,
                                hit_effect = sparks.breaking,
                                target = collision.hits_navis,
                                self_type = collision.breaking,
                                damage = damage,
                                stamina = stamina,
                                hit_mod = 1,
                            })
                            if field.break_empty(px, py) then
                                local cx, cy = field.center(px, py)
                                battle.effect(Vec3.new(cx, cy, 0), BREAK_FX, me.alliance)
                                broke_any = true
                            end
                        end
                    end
                    if broke_any then
                        battle.play_sound(BREAK_SOUND)
                    end
                    me.step, me.step_init = HOLD, 0
                end
            elseif step == HOLD then
                if me.step_init == 0 then
                    s.timer = 0
                    me.step_init = 4
                end
                s.timer += 1
                if s.timer >= HOLD_TICKS then
                    me:set_animation(anims.PANLOUT_END)
                    attachment.attach(me, panlout_tool, "related", 1)
                    me.step, me.step_init = RETRACT, 0
                end
            elseif step == RETRACT then
                if me.step_init == 0 then
                    s.timer = 0
                    me.step_init = 4
                end
                s.timer += 1
                if s.timer >= RETRACT_TICKS then
                    me.related1 = nil
                    me.attack_lockout = 10
                    me:exit_attack()
                end
            else
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

return crack
