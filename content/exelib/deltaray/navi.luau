--!strict
-- DeltaRay, the navi of the DeltaRay chip, as EXE6 and EXE5 share him (EXE6's
-- actor object #0x3D, `sub_80C2A78`; EXE5's #0x3D, 0x080C2018), brought by
-- its navi chip controller. He fades in on his user's panel, flashing, then
-- looks for the first enemy navi ahead (column by column, rows 1 to 3) and
-- a free panel by it, diagonally up (behind it in EXE6, the column past it
-- in EXE5's code, whichever way he faces); there he strikes with his sword
-- (a column of three in front of him, with a slash effect). Each time his
-- user presses A while dimmed during a strike, he goes on to the next
-- corner of the delta (up to three strikes), as long as the panel is free;
-- then he returns home, bursts, and leaves. Without an enemy navi ahead, he
-- only marks the air. EXE5's, in the own-gauges mode, aims at the
-- enemy navi his side tracks instead (behind it toward his side's end). See
-- docs/engine/chip-table.md (navi chip subtype 28).
--
-- Each game makes his kind (`deltaray.make`: his sprite, sounds, effects,
-- sword, burst and finish, and where EXE5's code differs: its candidate
-- column, its flashes, its tracking). EXE4's DeltaRay (its actor #0x3D,
-- 0x080C7238) is this code with EXE4's differences as the spec's: his
-- spawner, his search's first column, and his strike all at once.

local follow_effect = require("../follow_effect")
local regions = require("../regions")
local navi_left = require("@exelib/navi_chips/left")

-- What a chip summons him with: his palette (the chip's first parameter
-- picks it).
export type Summon = { palette: number }

-- A game's DeltaRay.
export type Spec = {
    id: string,
    sprite: SpriteAsset,
    sounds: { appear: Sound, arrive: Sound, mark: Sound, swing: Sound, burst: Sound },
    -- The flash above him as he arrives, the mark on his target, and his
    -- slash drawn over the column he strikes.
    flash: Effect,
    mark: Effect,
    slash: Effect,
    -- His sword: the game's attachment (`attach(owner, look, slot,
    -- options)`), its look and animation.
    attach: (owner: Object, look: AttachmentLook, which: Slot, options: AttachmentOptions?) -> Object?,
    sword: AttachmentLook,
    sword_anim: number,
    -- His strike's hit (what it is and what it hits).
    self_type: CollisionType,
    target: CollisionType,
    -- His finish's animation, and his burst (the follow effect's look 4):
    -- its kind's id, its sprite, and whether it is shown as he is (EXE6's).
    finish_anim: number,
    burst: { id: string, sprite: SpriteAsset, copies_visibility: boolean },
    -- The palette flashes EXE6's strike and burst make (EXE5's make none).
    flashes: boolean,
    -- The column of his first candidate panel from an enemy navi's column
    -- `x` and his facing `f`: EXE6's behind it, EXE5's `x + 1`.
    candidate_x: (x: number, f: number) -> number,
    -- EXE5's: in the own-gauges mode he aims at the enemy navi his
    -- side tracks (attack phase 0x1C).
    tracks: boolean,
    -- EXE4.5 uses the operator's target in phase 0x1C and chains automatically.
    operation_target: ((side: number) -> Object?)?,
    -- EXE4's (nil: EXE6's and EXE5's). His spawner (0x080C76CE) keeps
    -- neither his user, nor its facing, nor the element, and his height is
    -- his side, which his init keeps.
    summoned_alone: boolean?,
    -- The column his search starts at (EXE6's and EXE5's: the one ahead of
    -- him; EXE4's 2, or 5 for side 1: 0x080C73D6).
    first_column: ((me: Object) -> number)?,
    -- His strike (0x080C753C, ProtoMan's slash 0x080C71AA): the sword, the
    -- hit, its slash and the swing's sound as it starts (EXE6's and EXE5's
    -- hit 10 ticks in), his sword away as it ends (theirs as he vanishes,
    -- goes home, finishes and leaves).
    strike_at_once: boolean?,
}

export type State = {
    -- His palette (from Param1).
    palette: number,
    -- The controller waiting for him (its pointer sits in his
    -- ExtraVars[1]).
    controller: Object?,
    -- His facing for the strike (ExtraVars +0x0C; the sprite's flip value).
    facing: number,
    -- His home panel (y << 8 | x, ExtraVars +0x10).
    home: number,
    -- The target panel found (+0x14, +0x15), and the first candidate
    -- (+0x16, +0x17) with its flag (+0x18: its x).
    target_x: number,
    target_y: number,
    first_x: number,
    first_y: number,
    first_found: number,
    -- The user asked for another strike (+0x19).
    again: number,
    -- How white he is, 0 to 31 (his header's byte +0x19).
    glow: number,
}

local deltaray = {}

-- What he looks for (by side, EXE6's `off_80C2F2C`: an enemy navi's body),
-- and a panel he can stand on: solid, and none of these (by side).
local ENEMY_NAVI = { [0] = 0x0400_0000, 0x0800_0000 }
local STAND_FORBID = { [0] = 0x0788_0080, 0x0B88_0080 }

-- The delta's steps from one corner to the next, x toward his front
-- (EXE6's `byte_80C2F20`), by strike.
local STEPS = { [0] = { -1, -1 }, { 2, 1 }, { -2, 1 }, { 0, 0 } }

-- EXE6's candidate: behind the enemy navi, from his facing.
function deltaray.behind(x: number, f: number): number
    return x - f
end

-- EXE5's: the column past it, x + 1, whichever way he faces (0x080C1C0C:
-- the code computes the step back and then adds 1).
function deltaray.plus_one(x: number, _f: number): number
    return x + 1
end

-- His burst (the follow effect's look 4): it shows for its timer (60
-- ticks, which his burst sets again), in animation 1 below 55.
local BURST_TICKS, BURST_SWITCH = 0x3C, 0x37

-- EXE6's `sub_80E3EB4` (EXE5's 0x080E4024, EXE4's 0x080E5AA0): the burst's
-- routine.
local function burst_update(me: Object)
    if me.action == 0 then
        me.action = 4
        me.timer = BURST_TICKS
    end
    if me.timer < BURST_SWITCH then
        me.anim = 1
    end
    local left = me.timer - 1
    me.timer = left
    if left <= 0 then
        me:set_lifecycle("destroy")
    end
end

-- A game's DeltaRay: his kind, and the chip's navi hook.
function deltaray.make(spec: Spec): {
    kind: Kind,
    summon: (args: Summon) -> (user: Object, controller: Object, spec: NaviChipSpec) -> Object?,
}
    local function st(me: Object): State
        return me.state :: State
    end

    local at_once = spec.strike_at_once == true

    local BURST = follow_effect.make {
        id = spec.burst.id,
        sprite = spec.burst.sprite,
        anim = 0,
        palette = 0,
        copies_visibility = spec.burst.copies_visibility,
        update = burst_update,
    }

    -- His sword let go (his first related slot), where his game lets it go.
    local function let_go(me: Object)
        if not at_once then
            me.related1 = nil
        end
    end

    local function next_phase(me: Object, phase: number)
        me.phase, me.phase_init = phase, 0
    end

    -- `sub_80C2B3C`: he fades in (flickering), losing his glow 2 a tick.
    local function fade_in(me: Object)
        local s = st(me)
        if me.phase_init == 0 then
            s.glow = 0x1F
            battle.play_sound(spec.sounds.appear)
            me.timer = 0
            me.phase_init = 4
            return
        end
        me.visible = true
        local t = me.timer + 1
        me.timer = t
        if bit32.band(t, 1) ~= 0 then
            me.visible = false
        end
        local glow = s.glow - 2
        s.glow = glow
        if glow > 0 then
            return
        end
        me.visible = true
        s.glow = 0
        next_phase(me, 4)
    end

    -- `sub_80C2B8C`: a flash above him, 60 ticks; then on to the attack
    -- (EXE5's, in the own-gauges mode, at its phase 0x1C), or gone if
    -- his panel isn't solid.
    local function arrive(me: Object)
        if me.phase_init == 0 then
            me.timer = 0x3C
            local p = me.pos
            battle.effect(Vec3.new(p.x, p.y, p.z + 0x14_0000), spec.flash)
            battle.play_sound(spec.sounds.arrive)
            me.phase_init = 4
            return
        end
        local left = me.timer - 1
        me.timer = left
        if left > 0 then
            return
        end
        if not field.check(me.panel_x, me.panel_y, 0x10, 0) then
            me:set_lifecycle("destroy")
            return
        end
        st(me).facing = bit32.bxor(me.alliance, me.flip)
        me:set_action(4)
        if spec.operation_target or (spec.tracks and battle.own_gauges()) then
            me.phase = 0x1C
        end
    end

    local ARRIVE_PHASES = { [0] = fade_in, [4] = arrive }

    -- `sub_80C2B20`.
    local function arriving(me: Object)
        local f = ARRIVE_PHASES[me.phase]
        if not f then
            error(string.format("DeltaRay phase %#x reads past his table (off_80C2B34)", me.phase))
        end
        f(me)
    end

    -- A panel he can stand on.
    local function can_stand(me: Object, x: number, y: number): boolean
        return field.check(x, y, 0x10, STAND_FORBID[me.alliance])
    end

    -- His target found: the enemy navi's panel (FuturePanel, the delta's
    -- center), 30 ticks.
    local function found(me: Object, x: number, y: number)
        me.future_panel_x, me.future_panel_y = x, y
        me.timer2 = 0
        me.timer = 0x1E
        next_phase(me, 4)
    end

    -- None: 15 ticks, and Timer2 0xFF.
    local function not_found(me: Object)
        me.timer2 = 0xFF
        me.timer = 0xF
        next_phase(me, 4)
    end

    -- `sub_80C2C14`: from the column ahead, the first enemy navi (rows 1 to
    -- 3) whose candidate panel, a row up, is one he can stand on.
    local function search(me: Object)
        local s = st(me)
        s.first_found, s.first_x, s.first_y = 0, 0, 0
        local f = me.facing
        local x = if spec.first_column then spec.first_column(me) else me.panel_x + f
        while true do
            for y = 1, 3 do
                if field.check(x, y, ENEMY_NAVI[me.alliance], 0) then
                    local cx, cy = spec.candidate_x(x, f), y - 1
                    if s.first_found == 0 then
                        s.first_found = cx
                        s.first_x, s.first_y = cx, cy
                    end
                    if field.valid(cx, cy) then
                        s.target_x, s.target_y = cx, cy
                        if can_stand(me, cx, cy) then
                            return found(me, x, y)
                        end
                    end
                end
            end
            x += f
            if not field.valid(x, 1) then
                break
            end
        end
        not_found(me)
    end

    -- EXE5's phase 0x1C (0x080C1E68): the enemy navi his side tracks, its
    -- candidate behind it toward his side's end, a row up.
    local function track(me: Object)
        local s = st(me)
        s.first_found, s.first_x, s.first_y = 0, 0, 0
        local target = spec.operation_target
        local t = if target then target(me.alliance) else battle.tracked(me.alliance)
        if not t then
            return not_found(me)
        end
        local x, y = t.panel_x, t.panel_y
        local cx, cy = int.u8(x + (me.alliance * 2 - 1)), int.u8(y - 1)
        s.first_found, s.first_x, s.first_y = cx, cx, cy
        if not (cx >= 1 and cx <= 6 and cy >= 1 and cy <= 3) then
            return not_found(me)
        end
        s.target_x, s.target_y = cx, cy
        if not can_stand(me, cx, cy) then
            return not_found(me)
        end
        found(me, x, y)
    end

    -- `sub_80C2CB4`: a mark (lasting his timer) on the target panel; then the
    -- strike, or (no target) the end.
    local function mark(me: Object)
        if me.phase_init == 0 then
            local cx, cy = field.center(me.future_panel_x, me.future_panel_y)
            local fx = battle.effect(Vec3.new(cx, cy, 0), spec.mark)
            if fx then
                fx.timer = me.timer
            end
            battle.play_sound(spec.sounds.mark)
            me.phase_init = 4
            return
        end
        local left = me.timer - 1
        me.timer = left
        if left > 0 then
            return
        end
        if me.timer2 ~= 0 then
            me:set_action(8)
            return
        end
        st(me).again = 1
        next_phase(me, 8)
    end

    -- `sub_80C2EC4`: step `n` of the delta: his facing for it, the next corner
    -- (FuturePanel), Timer2 n + 1; whether he can stand there.
    local function step(me: Object, n: number): boolean
        st(me).facing = bit32.bxor(bit32.band(n, 1), bit32.bxor(me.alliance, me.flip))
        local d = STEPS[n]
        if not d then
            error(string.format("DeltaRay step %d reads past byte_80C2F20", n))
        end
        me.future_panel_x += d[1] * me.facing
        me.future_panel_y += d[2]
        me.timer2 = n + 1
        local x, y = me.future_panel_x, me.future_panel_y
        return field.valid(x, y) and can_stand(me, x, y)
    end

    -- `loc_80C2D06`: vanishing (animation 4, 3 ticks, his sword let go); then
    -- home after the third strike, the next strike if asked for and possible,
    -- or the end.
    local function vanish(me: Object)
        if me.phase_init == 0 then
            let_go(me)
            me.anim = 4
            me.timer = 3
            me.phase_init = 4
            return
        end
        local left = me.timer - 1
        me.timer = left
        if left > 0 then
            return
        end
        if me.timer2 == 3 then
            return next_phase(me, 0x14)
        end
        local s = st(me)
        if s.again ~= 0 and step(me, me.timer2) then
            s.again = 0
            return next_phase(me, 0xC)
        end
        me:set_action(8)
    end

    -- `sub_80C2D56`: appearing on the corner (animation 3), 3 ticks.
    local function appear_at(me: Object)
        if me.phase_init == 0 then
            me.anim = 3
            me.sprite:set_flip(st(me).facing)
            me.timer = 3
            me.panel_x, me.panel_y = me.future_panel_x, me.future_panel_y
            me:set_coordinates_from_panel()
            me.phase_init = 4
            return
        end
        local left = me.timer - 1
        me.timer = left
        if left <= 0 then
            next_phase(me, 0x10)
        end
    end

    -- `sub_80C2EB0`: his side's player pressed A while dimmed.
    local function asked_again(me: Object): boolean
        if spec.operation_target then
            return true
        end
        local p = battle.player(me.alliance) :: Object
        return p:dimmed_pressed("a")
    end

    -- `sub_80C2D8C`: the strike: his sword out (animation 5), 20 ticks; at 10
    -- left (EXE6's with a flash) the hit (a column of three, 16 pixels up) and
    -- the slash on the panel he faces. A press while more than 5 are left
    -- asks for another.
    -- The hit (a column of three, 16 pixels up) and the slash on the panel
    -- he faces (EXE6's with a flash).
    local function hit(me: Object)
        local s = st(me)
        if spec.flashes then
            battle.palette_flash(0, 5, true)
        end
        local x, y = me.panel_x + (1 - 2 * s.facing), me.panel_y
        local box = battle.hitbox(me, {
            panel_x = x,
            panel_y = y,
            element = 0,
            z = 0x10_0000,
            region = regions.wide,
            hit_effect = nil,
            target = spec.target,
            self_type = spec.self_type,
            damage = me.damage,
            stamina = me.stamina,
            hit_mod = 3,
        })
        if box then
            box.run_while_dimmed = true
        end
        local cx, cy = field.center(x, y)
        battle.effect(Vec3.new(cx, cy, 0x10_0000), spec.slash, s.facing)
    end

    local function strike(me: Object)
        local s = st(me)
        if me.phase_init == 0 then
            me.anim = 5
            me.anim_loaded = 6
            local options: AttachmentOptions = { anim = spec.sword_anim, while_dimmed = true }
            if at_once then
                me.timer = 0x14
                spec.attach(me, spec.sword, "related", options)
                hit(me)
                battle.play_sound(spec.sounds.swing)
            else
                spec.attach(me, spec.sword, "related", options)
                battle.play_sound(spec.sounds.swing)
                me.timer = 0x14
            end
            me.phase_init = 4
            return
        end
        local t = me.timer
        if t > 5 and asked_again(me) then
            s.again = 1
        end
        if not at_once and t == 0xA then
            hit(me)
        end
        local left = t - 1
        me.timer = left
        if left <= 0 then
            if at_once then
                me.related1 = nil
            end
            next_phase(me, 8)
        end
    end

    -- `sub_80C2E30`: back home (animation 3, facing away), 3 ticks.
    local function home(me: Object)
        if me.phase_init == 0 then
            let_go(me)
            me.anim = 3
            me.sprite:set_flip(bit32.bxor(bit32.bxor(me.alliance, me.flip), 1))
            me.timer = 3
            local h = st(me).home
            me.panel_x, me.panel_y = bit32.band(h, 0xFF), bit32.rshift(h, 8)
            me:set_coordinates_from_panel()
            me.phase_init = 4
            return
        end
        local left = me.timer - 1
        me.timer = left
        if left <= 0 then
            next_phase(me, 0x18)
        end
    end

    -- `sub_80C2FBC`: a burst (60 ticks) on (x, y), with a sound (and EXE6's
    -- white flash of 20 ticks).
    local function burst(me: Object, x: number, y: number)
        local cx, cy = field.center(x, y)
        local fx = BURST.spawn(me, Vec3.new(cx, cy, 0), bit32.bxor(me.alliance, me.flip))
        if fx then
            fx.timer = 0x3C
        end
        battle.play_sound(spec.sounds.burst)
        if spec.flashes then
            battle.palette_flash(0, 0x14, true)
        end
    end

    -- `sub_80C2E6E`: the finish (the game's animation), a burst in the middle
    -- row beside his last corner, 60 ticks (to 0); then the end.
    local function finish(me: Object)
        if me.phase_init == 0 then
            let_go(me)
            me.anim = spec.finish_anim
            me.timer = 0x3C
            local x = me.future_panel_x + (if bit32.bxor(me.alliance, me.flip) ~= 0 then -1 else 1)
            burst(me, x, 2)
            me.phase_init = 4
            return
        end
        local left = me.timer - 1
        me.timer = left
        if left == 0 then
            me:set_action(8)
        end
    end

    local ATTACK_PHASES: { [number]: (Object) -> () } = {
        [0] = search,
        [4] = mark,
        [8] = vanish,
        [0xC] = appear_at,
        [0x10] = strike,
        [0x14] = home,
        [0x18] = finish,
    }
    if spec.tracks or spec.operation_target then
        ATTACK_PHASES[0x1C] = track
    end

    -- `sub_80C2BE6`.
    local function attacking(me: Object)
        local f = ATTACK_PHASES[me.phase]
        if not f then
            error(string.format("DeltaRay phase %#x reads past his table (off_80C2BF8)", me.phase))
        end
        f(me)
    end

    -- `sub_80C2F40`: vanishing (animation 4, 5 ticks), then gone.
    local function leave(me: Object)
        if me.phase == 0 then
            if me.anim ~= 4 then
                me.anim = 4
                let_go(me)
                me.timer = 5
                me.phase = 4
                return
            end
        else
            local left = me.timer - 1
            me.timer = left
            if left > 0 then
                return
            end
        end
        me.visible = false
        me:set_lifecycle("destroy")
    end

    local ACTIONS = { [0] = arriving, [4] = attacking, [8] = leave }

    -- `sub_80C2AF8`: act; step the sprite (while dimmed too); his glow tints
    -- him white (`sub_80C2F84`).
    local function tick(me: Object)
        local action = ACTIONS[me.action]
        if not action then
            error(string.format("DeltaRay action %#x reads past his table (off_80C2B10)", me.action))
        end
        action(me)
        me:update_sprite_while_dimmed()
        me.sprite.color_shader = st(me).glow * 0x421
    end

    -- `sub_80C2A9C`: on his panel, on the ground, white; then his first
    -- update.
    local function init(me: Object)
        local sprite = me.sprite
        sprite:load(spec.sprite)
        sprite.shadow = "ground"
        me.anim = 0
        me.anim_loaded = 0
        sprite:set_animation(0)
        me:set_coordinates_from_panel()
        if not spec.summoned_alone then
            local p = me.pos
            me.pos = Vec3.new(p.x, p.y, 0)
        end
        sprite:set_flip(bit32.bxor(me.alliance, me.flip))
        st(me).home = bit32.bor(me.panel_x, bit32.lshift(me.panel_y, 8))
        sprite.palette = st(me).palette
        sprite.color_shader = 0x7FFF
        me.visible = true
        me:set_lifecycle("update")
        tick(me)
    end

    -- `sub_80C2F76`: the controller moves on, and he goes.
    local function gone(me: Object)
        local controller = st(me).controller
        if controller then
            navi_left(controller)
        end
        me:free()
    end

    local kind = new.kind {
        id = spec.id,
        pool = "actor",
        state = {
            controller = "object",
            facing = "u8",
            home = "u16",
            target_x = "u8",
            target_y = "u8",
            first_x = "u8",
            first_y = "u8",
            first_found = "u8",
            again = "u8",
            glow = "u8",
            palette = "u8",
        },
        -- `sub_80C2A78`.
        update = function(me: Object)
            local l = me.lifecycle
            if l == "init" then
                init(me)
            elseif l == "update" then
                tick(me)
            else
                gone(me)
            end
        end,
    }

    -- `sub_80C2F96`: the DeltaRay chip's navi hook: DeltaRay for `user`,
    -- reporting to `controller`. (His position is the spawner's registers,
    -- all of which his init overwrites.)
    local function summon(args: Summon): (user: Object, controller: Object, spec: NaviChipSpec) -> Object?
        return function(user: Object, controller: Object, nspec: NaviChipSpec): Object?
            local alone = spec.summoned_alone == true
            local pos = if alone
                then Vec3.new(nspec.panel_x + nspec.panel_y * 0x100, nspec.element, user.alliance)
                else Vec3.zero
            local o = battle.spawn(kind, pos)
            if not o then
                return nil
            end
            o.panel_x, o.panel_y = nspec.panel_x, nspec.panel_y
            o.alliance = user.alliance
            if not alone then
                o.element = nspec.element
                o.flip = user.flip
                o.related1 = user
            end
            o:set_damage_word(nspec.damage)
            local s = o.state :: State
            s.controller = controller
            s.palette = args.palette
            return o
        end
    end

    return { kind = kind, summon = summon }
end

return deltaray
