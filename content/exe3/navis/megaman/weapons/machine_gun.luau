--!strict
-- EXE3 Guts Style Machine Gun (A6BE 0x080B1EDC / A3XJ 0x080B28EC, triggered by 5 quick B presses
-- via `rapid_presses` -> `actions.forced_charged_shot` at 0x080B55FA):
-- - Sets temporary action SuperArmor (`[navi_data + 0xF] |= 0x81` at 0x080B1EDE, checked as `0xC0`
--   at 0x080B4D52, cleared on exit at 0x080B46AE) so the shooter cannot flinch or be dragged while firing.
-- - Immediately loads the Guts Style buster-shoot animation (`0x0C + style_index = 0x0D`, 5 frames of 1t:
--   frame 0 arm raise, frame 1 big flash, frame 2 med flash [flag 0x01], frame 3 small flash, frame 4 arm out [flag 0x80]).
-- - Fires 6 rapid shots at 5-tick intervals on frame 2 (`0x080B1F28`), reloading `0x0D` on frame 4 (`0x080B1F7A`),
--   each dealing `(stats.attack + 1) * buster_mult` damage and honoring BrakBust (`stats.brake_buster`).
-- - Verified against projectile table `0x080D5CE4` (A6BE) / `0x080D671C` (A3XJ):
--   - Shots 1..5 (rows 0x0A / 0x0B): `hit_mod = 1` (flinch without mercy flash so all 6 shots connect)
--   - Shot 6     (rows 0x0F / 0x10): `hit_mod = 3` (flinch + 120t mercy invulnerability flash)

local anims = require("../../../lib/anims")
local api = require("../../../rules/api")
local collision = require("../../../rules/collision")
local projectile = require("../../../lib/projectile")
local shot = require("../../../objects/projectile")
local sparks = require("../../../lib/sparks")

local machine_gun = {}

local START, WAIT_FIRE, WAIT_END, RECOVER = 0x0, 0x4, 0x8, 0xC
local SHOTS = 6
local SHOT_Z = 0x18_0000
local SHOT_SOUND = asset.sound("buster-shot")

local SHOT = shot.variant {
    id = "guts/machine-gun/shot",
    collision = { is = collision.attack, hits = collision.hits_navis },
    hit_mod = 1,
    element = "null",
    spark = sparks.plain,
}

local BREAK_SHOT = shot.variant {
    id = "guts/machine-gun/break-shot",
    collision = { is = collision.breaking, hits = collision.hits_navis },
    hit_mod = 1,
    element = "null",
    spark = sparks.breaking,
}

local FINAL_SHOT = shot.variant {
    id = "guts/machine-gun/final-shot",
    collision = { is = collision.attack, hits = collision.hits_navis },
    hit_mod = 3,
    element = "null",
    spark = sparks.plain,
}

local FINAL_BREAK_SHOT = shot.variant {
    id = "guts/machine-gun/final-break-shot",
    collision = { is = collision.breaking, hits = collision.hits_navis },
    hit_mod = 3,
    element = "null",
    spark = sparks.breaking,
}

type State = { timer: number }

-- A6BE 0x080B1F08: immediately load `0x0C + style` anim, set shot count = 6, enter WAIT_FIRE.
local function start(me: Object, s: State)
    me:set_animation(anims.buster_shoot(me))
    me.anim_loaded = 0xFF
    me.attack_count = SHOTS
    me:set_status("using_action", true)
    me.step, me.step_init = WAIT_FIRE, 0
    s.timer = 0
end

-- A6BE 0x080B1F28: wait for anim 0x0D frame 2 (flag 0x01, 3 ticks after load), then fire.
local function wait_fire(me: Object, s: State)
    s.timer += 1
    if s.timer < 3 then
        return
    end
    local stats = battle.navi(me.alliance)
    local mult: number = stats.buster_mult or 1
    if mult < 1 then
        mult = 1
    end
    local damage = (stats.attack + 1) * mult
    local breaking: boolean = stats.brake_buster == true
    local last = me.attack_count <= 1
    local used = if last then (if breaking then FINAL_BREAK_SHOT else FINAL_SHOT) else (if breaking then BREAK_SHOT else SHOT)
    me.attack_count -= 1
    battle.play_sound(SHOT_SOUND)
    projectile.fire(me, { variant = used, damage = damage, z = SHOT_Z })
    me.step, me.step_init = WAIT_END, 0
    s.timer = 0
end

-- A6BE 0x080B1F7A: wait for anim 0x0D frame 4 (flag 0x80, 2 ticks after fire); reload for next shot or recover.
local function wait_end(me: Object, s: State)
    s.timer += 1
    if s.timer < 2 then
        return
    end
    if me.attack_count > 0 then
        me:set_animation(anims.buster_shoot(me))
        me.anim_loaded = 0xFF
        me.step, me.step_init = WAIT_FIRE, 0
        s.timer = 0
    else
        me.step, me.step_init = RECOVER, 0
        s.timer = 1
    end
end

-- A6BE 0x080B1FA6 -> 0x080B4680: 1-tick tail, then clear rapid presses & temporary SuperArmor and exit.
local function recover(me: Object, s: State)
    s.timer -= 1
    if s.timer <= 0 then
        me.related1 = nil
        me.rapid_presses, me.rapid_window = 0, 0
        api.clear_guts_mg_armor(me.alliance)
        me:set_status("super_armor", battle.navi(me.alliance).super_armor)
        me:exit_attack()
    end
end

machine_gun.action = new.action {
    id = "guts/machine-gun",
    state = { timer = "i16" },
    update = function(me: Object, s: State)
        -- A6BE 0x080B1EDE: every tick grants action SuperArmor (0x80) + using_action (0x01).
        me:set_status("using_action", true)
        me:set_status("super_armor", true)
        api.hold_guts_mg_armor(me.alliance)
        local step = me.step
        if step == START then
            start(me, s)
        elseif step == WAIT_FIRE then
            wait_fire(me, s)
        elseif step == WAIT_END then
            wait_end(me, s)
        elseif step == RECOVER then
            recover(me, s)
        else
            error(string.format("Guts Machine Gun phase %#x out of range", step))
        end
    end,
}

return machine_gun
