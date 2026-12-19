--!strict
-- The bombs' and seeds' throw, as EXE5 and EXE6 share it (EXE6's action 0x12,
-- `sub_80EB628`; EXE5's 0x12; EXE4's 0x09, 0x080EB3FE), of a game's
-- `ThrowLook` (its sound, attachment kind or hold, and release):
-- the navi winds up with the thing in hand (an attachment), throws it on
-- the tenth tick (it leaves from 4 pixels ahead, 48 up), and stands for 11
-- more, then 6 ticks of recovery. Each chip composes its own
-- (`throw.action { held = ..., thrower = ... }`): what it holds, and what
-- throws what it throws (docs/design/content-model-v2.md §5.1).

local attachment = require("../attachment")

local throw = {}

export type State = {
    -- Ticks into the throw, then the recovery's countdown.
    timer: number,
}

-- One state for every throw: a throw continues the last one's attack
-- variables, as the original's one action does.
throw.STATE = { timer = "u16" }

-- The phases, on the attack's step.
local THROW, RECOVER = 0x0, 0x4

local ANIM_THROW = 6
-- The throw leaves on this tick, and the phase ends on this one.
local RELEASE_TICK, THROW_TICKS = 9, 0x15
local RECOVER_TICKS = 5
-- Where the thrown thing starts: ahead of the navi and up, 16.16.
local RELEASE_AHEAD, RELEASE_UP = 4 * 0x10000, 0x30 * 0x10000

local function set_phase(me: Object, step: number)
    me.step = step
    me.step_init = 0
end

-- Where a thrown thing leaves from.
function throw.release_point(me: Object): Vec3
    local p = me.pos
    return Vec3.new(p.x + me.facing * RELEASE_AHEAD, p.y, p.z + RELEASE_UP)
end

-- The damage word a thrown thing carries: the attack's damage and hit
-- parameter plus the Atk+ bonus.
function throw.damage_word(me: Object): number
    return int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
end

-- Where a game's thrown thing leaves from: ahead of the navi, or toward the
-- other side's area whichever way it faces (`look.releases_by_side`,
-- EXE4's). (EXE4's original leaves right of the navi whatever its side: a
-- side-1 navi's thing left 4 pixels behind it and flew 8 pixels further,
-- landing later. saito's leaves right of the canonical side's navi and
-- left of the other side's: docs/engine/side-symmetry.md.)
local function release_point(me: Object, look: ThrowLook): Vec3
    if not look.releases_by_side then
        return throw.release_point(me)
    end
    local p = me.pos
    local toward = field.side_sign(me.alliance)
    return Vec3.new(p.x + toward * RELEASE_AHEAD, p.y, p.z + RELEASE_UP)
end

-- A chip's throw, of a game's `look`.
function throw.action(spec: ThrowSpec, look: ThrowLook): Action
    local SOUND = look.sound
    local anim_throw = look.anim or ANIM_THROW
    -- `sub_80EB644`: wind up, throw on the tenth tick, stand.
    local function wind_up(me: Object, s: State)
        if me.step_init == 0 then
            me:set_animation(anim_throw)
            me:open_counter_window()
            local hold = look.hold
            if hold then
                hold(me, spec.held, spec.held_anim or 0)
            else
                attachment.attach(look.attachment, me, spec.held, "related", { anim = spec.held_anim, palette_add = spec.held_palette })
            end
            battle.play_sound(SOUND)
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
        end
        if s.timer == RELEASE_TICK then
            -- BR4J uses the alliance for both release and landing. Some
            -- throwers read user.facing here, others inherit user.flip.
            local flip = if look.alliance_direction then me.flip else 0
            if flip ~= 0 then me.flip = 0 end
            spec.thrower.throw(me, release_point(me, look), throw.damage_word(me))
            if flip ~= 0 then me.flip = flip end
            -- Let go of what it held.
            me.related1 = nil
            me.overlay = nil
        end
        local t = s.timer + 1
        s.timer = t
        if t >= THROW_TICKS then
            set_phase(me, RECOVER)
        end
    end

    -- `sub_80EB758`: 6 ticks, then back to idle.
    local function recover(me: Object, s: State)
        if me.step_init == 0 then
            s.timer = RECOVER_TICKS
            me.step_init = 4
        end
        local t = s.timer - 1
        s.timer = t
        if t < 0 then
            me:exit_attack()
        end
    end

    -- `sub_80EB628`.
    local function update(me: Object, s: State)
        local step = me.step
        if step == THROW then
            wind_up(me, s)
        elseif step == RECOVER then
            recover(me, s)
        else
            error(string.format("throw phase %#x reads past off_80EB63C", step))
        end
    end

    return new.action { id = spec.id, state = throw.STATE, args = spec, update = update }
end

return throw
