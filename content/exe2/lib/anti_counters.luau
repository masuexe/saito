--!strict
-- EXE2 native Anti-Trap counteractions & dimming controllers:
--   - AntiDmg counteraction (`em00atk[53]` AE2E `0x08088F2E`): 8t flinch wince (SFX 0xB6) -> puff + 8t hidden ->
--     mid-air ninja throw at z=48px (anims `41/42/43` on `00-00`) -> shuriken (`100` dmg, `hit_mod = 1`) -> land in `4`.
--   - BodyGrd counteraction (`Chip 301` PA): 18-shuriken barrage (`100` dmg × 18).
--   - AntiSwrd counteraction (`em00atk[54]` AE2E `0x080890DE`): chime (`0x112`), 3 sequential sword swings
--     (anim `7` + blade `0c-00`, SFX `0x75`) firing SonicBoom waves (`100` dmg, `hit_mod = 1`), anim `8` recover.
--   - AntiRecv dimming controller: damages healer instead of healing + curse spark + SFX `0x127` (`dim-chime`).

local anims = require("./anims")
local attachment = require("../objects/attachment")
local dimming_chips = require("@exelib/dimming")
local regions = require("@exelib/regions")
local shuriken = require("../objects/shuriken")
local slot = require("@exelib/slot")
local sonic_boom = require("../objects/sonic_boom")

local counters = {}

local DECOY_FX = new.effect { sprite = asset.sprite("gater-5"), anim = 0, palette = 0, steps = 51 } -- AE2E Eff00[0x4B]: `14-09` decoy doll
local WARP_DEPART_FX = new.effect { sprite = asset.sprite("navi-warp-beam"), anim = 2, palette = 0, steps = 4 } -- AE2E Eff00[0x16]
local CURSE_FX = new.effect { sprite = asset.sprite("hit-spark"), anim = 7, palette = 0, steps = 24 }
local SWORD_BLADE = attachment.look { sprite = asset.sprite("sword"), palette = 0 }

local FAKE_HIT_SOUND = asset.sound("areagrab-blocked") -- ROM 0xB6 (`0x08088F78`)
local SWORD_SOUND = asset.sound("sword-swing") -- ROM 0x75 (`0x0808912A`)
local ANTISWRD_SOUND = asset.sound("slasher-hold") -- ROM 0x109 (`0x08089108`)
local TRAP_MARK_SOUND = asset.sound("dim-chime") -- ROM 0x127

type AntiDmgState = { timer: number, shots: number }
type TimerState = { timer: number }

local function make_shuriken_counter(id: string, default_shots: number): Action
    return new.action {
        id = id,
        state = { timer = "u16", shots = "u8" },
        update = function(me: Object, s: AntiDmgState)
            local step = me.step
            if step == 0 then
                if me.step_init == 0 then
                    me:set_animation(anims.FLINCH)
                    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
                    me:set_status("sliding", false)
                    me:set_status("moving", true)
                    me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
                    me:reserve_panel(me.panel_x, me.panel_y)
                    me.collision:set_region(nil)
                    battle.clear_linked(me.alliance)
                    battle.play_sound(FAKE_HIT_SOUND)
                    s.timer = 8
                    me.step_init = 4
                end
                s.timer -= 1
                if s.timer > 0 then
                    return
                end
                battle.effect(me.pos, DECOY_FX)
                s.timer = 8
                me.step, me.step_init = 4, 0
            elseif step == 4 then
                me.visible = false
                s.timer -= 1
                if s.timer > 0 then
                    return
                end
                local p = me.pos
                me.pos = Vec3.new(p.x, p.y, 0x30_0000)
                me.visible = true
                me:set_animation(anims.NINJA_START)
                s.shots = if default_shots > 1 then default_shots else math.max(1, me.attack_variant)
                s.timer = 3
                me.step, me.step_init = 8, 0
            elseif step == 8 then
                s.timer -= 1
                if s.timer > 0 then
                    return
                end
                me:set_animation(anims.NINJA_THROW)
                local tx, ty = shuriken.target_enemy(me)
                if tx and ty then
                    local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    if bit32.band(damage, 0xFFFF) == 0 then
                        damage = 100
                    end
                    shuriken.spawn(me, tx, ty, me.attack_element, 1, damage)
                else
                    s.shots = 1
                end
                s.timer = 5
                me.step, me.step_init = 12, 0
            elseif step == 12 then
                s.timer -= 1
                if s.timer > 0 then
                    return
                end
                s.shots -= 1
                if s.shots > 0 then
                    s.timer = 5
                    me.step, me.step_init = 8, 0
                    return
                end
                me:set_animation(anims.NINJA_HOLD)
                s.timer = 30
                me.step, me.step_init = 16, 0
            elseif step == 16 then
                s.timer -= 1
                if s.timer > 0 then
                    return
                end
                local p = me.pos
                battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), WARP_DEPART_FX)
                me.pos = Vec3.new(p.x, p.y, 0)
                me.visible = true
                me:set_animation(anims.MOVE_ARRIVE)
                me.collision:set_region(regions.single)
                me:unreserve_panel(me.future_panel_x, me.future_panel_y)
                me:set_request("anti_damage_triggered", false)
                me:set_request("body_guard_triggered", false)
                me:set_status("moving", false)
                s.timer = 4
                me.step, me.step_init = 20, 0
            else
                s.timer -= 1
                if s.timer > 0 then
                    return
                end
                me.attack_lockout = 30
                me:exit_attack()
            end
        end,
    }
end

counters.anti_damage = make_shuriken_counter("anti/anti-damage-counter", 1)
counters.body_guard = make_shuriken_counter("anti/body-guard-counter", 18)

local SWINGS = 3
local SWING_TICKS = 22
local WAVE_AT = 7
local RECOVER_TICKS = 7

local function drop_weapon(me: Object)
    local held = slot.held(me, "related")
    if held and held.active then
        held:free()
    end
    slot.fill(me, "related", nil)
end

counters.anti_sword = new.action {
    id = "anti/anti-sword-counter",
    state = { timer = "u16" },
    update = function(me: Object, s: TimerState)
        local step = me.step
        if step == 0 then
            me.attack_count = SWINGS
            battle.play_sound(ANTISWRD_SOUND)
            me:open_counter_window()
            me:set_status_timer("invulnerable", 0xFFFF)
            me:set_status("invulnerable", true)
            me.step, me.step_init = 4, 0
        elseif step == 4 then
            if me.step_init == 0 then
                me:set_animation(anims.SWORD_SWING)
                battle.clear_linked(me.alliance)
                battle.play_sound(SWORD_SOUND)
                attachment.attach(me, SWORD_BLADE, "related", 0)
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
            end
            s.timer += 1
            if s.timer == WAVE_AT then
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                if bit32.band(damage, 0xFFFF) == 0 then
                    damage = 100
                end
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    sonic_boom.throw(me, sx, me.panel_y, me.attack_element, damage, {
                        hit_mod = 1,
                        pierces = false,
                    })
                end
            end
            if s.timer < SWING_TICKS then
                return
            end
            local left = me.attack_count - 1
            me.attack_count = int.u16(left)
            drop_weapon(me)
            if left > 0 then
                me.step_init = 0
                return
            end
            me:set_animation(anims.SWORD_RECOVER)
            me:set_request("anti_sword_triggered", false)
            me:set_status_timer("invulnerable", 0)
            me:set_status("invulnerable", false)
            s.timer = RECOVER_TICKS
            me.step, me.step_init = 8, 0
        elseif step == 8 then
            s.timer -= 1
            if s.timer > 0 then
                return
            end
            me:exit_attack()
        else
            drop_weapon(me)
            me:exit_attack()
        end
    end,
}

counters.anti_recovery = new.kind {
    id = "anti/anti-recovery-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "AntiRecv",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local healer = me.related1
                if healer then
                    -- AE2E `0x080837FE`: `lsl r0, r0, #1` -> deals 2x attempted heal!
                    local dmg = math.min(0xFFFF, me.damage * 2)
                    healer:subtract_hp(dmg)
                    local p = healer.pos
                    battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), CURSE_FX)
                    battle.play_sound(TRAP_MARK_SOUND)
                end
                me.timer = 30
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t < 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

return counters
