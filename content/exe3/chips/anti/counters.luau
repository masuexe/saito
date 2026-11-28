--!strict
-- EXE3 native Anti-Trap counteractions & dimming controllers:
--   - AntiDmg counteraction (Action 0x13, A6BE 0x080B2088): vanish with puff (SFX 0xB6),
--     throw diving shuriken (NO 90t post-counter flash/invis!), reappear cleanly.
--   - AntiSwrd counteraction (Action 0x2E, A6BE 0x080B3A40): chime (SFX 0x109), 3 sequential
--     sword swings (0x1D + blade 0c-00, SFX 0x75) firing SonicBoom waves (8 px/f, hit_mod 1,1,3).
--   - AntiRecv dimming controller (A6BE 0x080ADB16): hooks ANY heal via `navi:heal(amount, true)`
--     and deals `2 * amount` directly to the healer (`0x080ADA00`) with blasts + SFX 0x127.

local anims = require("../../lib/anims")
local attachment = require("../../objects/attachment")
local dimming_chips = require("@exelib/dimming")
local regions = require("@exelib/regions")
local shuriken = require("../../objects/shuriken")
local slot = require("@exelib/slot")
local sonic_boom = require("../../objects/sonic_boom")

local counters = {}

local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 12 }
local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 18 }
local SWORD_BLADE = attachment.look { sprite = asset.sprite("sword"), palette = 0 }

local ARRIVE_SOUND = asset.sound("arrive")
local SWORD_SOUND = asset.sound("sword-swing")
local ANTISWRD_SOUND = asset.sound("antiswrd-counter")
local BLAST_SOUND = asset.sound("hit-bomb")

type TimerState = { timer: number }

-- =============================================================================
-- 1. AntiDmg Counteraction (ActionRole::AntiDamageCounter, ROM Action 0x13)
-- =============================================================================
counters.anti_damage = new.action {
    id = "anti/anti-damage-counter",
    state = { timer = "u16" },
    update = function(me: Object, s: TimerState)
        local step = me.step
        if step == 0 then
            if me.step_init == 0 then
                me:set_animation(anims.idle(me))
                me:unreserve_panel(me.future_panel_x, me.future_panel_y)
                me:set_status("sliding", false)
                me:set_status("moving", true)
                me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
                me:reserve_panel(me.panel_x, me.panel_y)
                me.collision:set_region(nil)
                battle.clear_linked(me.alliance)
                s.timer = 3
                me.step_init = 4
            end
            local t = s.timer - 1
            s.timer = int.u16(t)
            if t >= 0 then
                return
            end
            local p = me.pos
            battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), PUFF_FX)
            battle.play_sound(ARRIVE_SOUND)
            me.step, me.step_init = 4, 0
        elseif step == 4 then
            me.visible = false
            if me.step_init == 0 then
                local tx, ty = shuriken.target_enemy(me)
                if tx and ty then
                    local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    if bit32.band(damage, 0xFFFF) == 0 then
                        damage = 100
                    end
                    shuriken.spawn(me, tx, ty, me.attack_element, 3, damage)
                end
                s.timer = 0x1E
                me.step_init = 4
            end
            local t = s.timer - 1
            s.timer = int.u16(t)
            if t < 0 then
                me.step, me.step_init = 8, 0
            end
        elseif step == 8 then
            me.visible = true
            if me.step_init == 0 then
                me:set_animation(anims.idle(me))
                me.collision:set_region(regions.single)
                me:unreserve_panel(me.future_panel_x, me.future_panel_y)
                me:set_request("anti_damage_triggered", false)
                me:set_status("moving", false)
                s.timer = 5
                me.step_init = 4
            end
            local t = s.timer - 1
            s.timer = int.u16(t)
            if t < 0 then
                me:exit_attack()
            end
        else
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 2. AntiSwrd Counteraction (ActionRole::AntiSwordCounter, ROM Action 0x2E)
-- =============================================================================
local SWINGS = 3
local SWING_TICKS = 0x15
local WAVE_AT = 0xC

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
                s.timer = SWING_TICKS
                me.step_init = 4
            end
            if s.timer == WAVE_AT then
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                if bit32.band(damage, 0xFFFF) == 0 then
                    damage = 100
                end
                local hit_mod = if me.attack_count == 1 then 3 else 1
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    sonic_boom.throw(me, sx, me.panel_y, me.attack_element, damage, {
                        hit_mod = hit_mod,
                        pierces = false,
                    })
                end
            end
            local t = s.timer - 1
            s.timer = int.u16(t)
            if t >= 0 then
                return
            end
            local left = me.attack_count - 1
            me.attack_count = int.u16(left)
            if left > 0 then
                drop_weapon(me)
                me.step_init = 0
                return
            end
            me.step, me.step_init = 8, 0
        elseif step == 8 then
            if me.step_init == 0 then
                me:set_request("anti_sword_triggered", false)
                me:set_status_timer("invulnerable", 0)
                me:set_status("invulnerable", false)
                s.timer = 5
                me.step_init = 4
            end
            local t = s.timer - 1
            s.timer = int.u16(t)
            if t < 0 then
                drop_weapon(me)
                me:exit_attack()
            end
        else
            drop_weapon(me)
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 3. AntiRecv Dimming Controller (KindRole::AntiRecovery, ROM 0x080ADB16)
--    Deals 2x the heal amount directly to the healer (0x080ADA00) + explosions.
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
                    -- ROM 0x080ADB32: `lsl r0, r0, #1` -> deals 2x heal amount directly via 0x080ADA00.
                    local dmg = math.min(0xFFFF, me.damage * 2)
                    healer:subtract_hp(dmg)
                    local p = healer.pos
                    battle.effect(Vec3.new(p.x - 0x0C_0000, p.y, p.z + 0x10_0000), BLAST_FX)
                    battle.effect(Vec3.new(p.x + 0x0C_0000, p.y, p.z + 0x18_0000), BLAST_FX)
                    battle.play_sound(BLAST_SOUND)
                    battle.shake_camera(2, 16)
                end
                me.timer = 24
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
