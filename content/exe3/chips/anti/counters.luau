--!strict
-- EXE3 native Anti-Trap counteractions & dimming controllers:
--   - AntiDmg counteraction (Action 0x13, A6BE 0x080B2088): 8t flinch wince (SFX 0xB6) -> puff + 8t hidden ->
--     mid-air ninja throw at z=48px (anims 0x33/0x34/0x35) -> shuriken (hit_mod=1) -> land in 0x0A with 30t lockout.
--   - AntiSwrd counteraction (Action 0x2E, A6BE 0x080B3A40): chime (SFX 0x109), 3 sequential
--     sword swings (0x1D + blade 0c-00, SFX 0x75) firing SonicBoom waves (8 px/f, z=0, hit_mod=1), 0x1F recover.
--   - AntiRecv dimming controller (A6BE 0x080ADB16): hooks ANY heal via `navi:heal(amount, true)`
--     and deals `2 * amount` directly to the healer (`0x080ADA00`) with `14-05` anim 7 curse spark + SFX 0x127 (`trap-mark`).

local anims = require("../../lib/anims")
local attachment = require("../../objects/attachment")
local dimming_chips = require("@exelib/dimming")
local regions = require("@exelib/regions")
local shuriken = require("../../objects/shuriken")
local slot = require("@exelib/slot")
local sonic_boom = require("../../objects/sonic_boom")

local counters = {}

local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local CURSE_FX = new.effect { sprite = asset.sprite("hit-sparks"), anim = 7, palette = 0, steps = 24 }
local SWORD_BLADE = attachment.look { sprite = asset.sprite("sword"), palette = 0 }

local ARRIVE_SOUND = asset.sound("arrive")
local SWORD_SOUND = asset.sound("sword-swing")
local ANTISWRD_SOUND = asset.sound("antiswrd-counter")
local TRAP_MARK_SOUND = asset.sound("trap-mark")

type AntiDmgState = { timer: number, shots: number }
type TimerState = { timer: number }

local NINJA_START_ANIM = 0x33 -- 3t [END]
local NINJA_THROW_ANIM = 0x34 -- 6t [END]
local NINJA_HOLD_ANIM = 0x35 -- 3t [END]

-- =============================================================================
-- 1. AntiDmg Counteraction (ActionRole::AntiDamageCounter, ROM Action 0x13 0x080B2088)
-- =============================================================================
counters.anti_damage = new.action {
    id = "anti/anti-damage-counter",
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
                battle.play_sound(ARRIVE_SOUND)
                s.timer = 8
                me.step_init = 4
            end
            s.timer -= 1
            if s.timer > 0 then
                return
            end
            battle.effect(me.pos, PUFF_FX)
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
            me:set_animation(NINJA_START_ANIM)
            s.shots = math.max(1, me.attack_variant)
            s.timer = 3
            me.step, me.step_init = 8, 0
        elseif step == 8 then
            s.timer -= 1
            if s.timer > 0 then
                return
            end
            me:set_animation(NINJA_THROW_ANIM)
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
            me:set_animation(NINJA_HOLD_ANIM)
            s.timer = 50
            me.step, me.step_init = 16, 0
        elseif step == 16 then
            s.timer -= 1
            if s.timer > 0 then
                return
            end
            local p = me.pos
            battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), PUFF_FX)
            me.pos = Vec3.new(p.x, p.y, 0)
            me.visible = true
            me:set_animation(anims.MOVE_ARRIVE)
            me.collision:set_region(regions.single)
            me:unreserve_panel(me.future_panel_x, me.future_panel_y)
            me:set_request("anti_damage_triggered", false)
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

-- =============================================================================
-- 2. AntiSwrd Counteraction (ActionRole::AntiSwordCounter, ROM Action 0x2E 0x080B3A40)
-- =============================================================================
local SWINGS = 3
local SWING_TICKS = 22 -- 00-00 anim 0x1D = 7t + 1t[0x01] + 2t + 2t + 10t = 22t [END]
local WAVE_AT = 7 -- frame 1 [0x01] trigger
local RECOVER_TICKS = 7 -- 00-00 anim 0x1F = 2t + 2t + 2t + 1t = 7t [END]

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
                    -- A6BE 0x080B3A96: r4 = 1 (`hit_mod = 1`) for ALL 3 SonicBooms!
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

-- =============================================================================
-- 3. AntiRecv Dimming Controller (KindRole::AntiRecovery, ROM 0x080ADB34)
--    Deals 2x the heal amount directly to the healer (0x080ADA00) + curse spark + SFX 0x127.
-- =============================================================================
counters.anti_recovery = new.kind {
    id = "anti/anti-recovery-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "AntiRecv",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local healer = me.related1
                if healer then
                    -- A6BE 0x080ADB38..0x080ADB58: `lsl r0, r0, #1` -> deals 2x heal amount directly via 0x080ADA00,
                    -- spawns Effect 0x00 row 0x11 (`14-05` anim 7, 24t) at `z + 16px`, and plays SFX `0x127` (`trap-mark`).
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
