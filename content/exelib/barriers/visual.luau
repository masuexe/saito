--!strict
-- A barrier's visual, as EXE5 and EXE6 share it (EXE6's effect object #7, `sub_80E0AD4`; EXE5's #7, 0x080E0AA0; EXE6's
-- docs/engine/dimming-chips.md §3.3): it sits on its navi at the look's attach point and follows the navi's barrier
-- (the collision data's): up, it shows; worn down, it goes down (and comes back up when the barrier grows back); with
-- the barrier gone, it goes. The navi links it (`barrier_visual`, AIData+0x60), and hides and shows it with itself
-- (its `shown`).
--
-- Each game makes its own kind (`visual.make`): EXE6's is blown away when wind pops the barrier (`sub_80E0C74`'s
-- popped branch, `sub_80E0D38`) and comes back up only on a navi that isn't bubbled (`sub_80E0CAA`); EXE5's has
-- neither (0x080E0C38, 0x080E0C5C: no blown action, no bubble status). EXE4's (effect #7, 0x080E2418) is EXE5's but
-- for what its `make` states besides: no test of its navi's being on the field, its place by its navi's offsets
-- rather than an attach point, no longer running while paused once the fight is on, its sprite stepped paused or
-- not, and its spawn taking its navi's side alone.

local element = require("@exelib/element")
local looks = require("@exelib/looks")
local visibility = require("@exelib/visibility")

local visual = {}

export type State = {
    barrier: Barrier,
    -- Shown with its navi (the original's +0x0C).
    shown: boolean,
    -- The hit modifier that popped the barrier (its ExtraVars+8).
    pop_hit_mod: number,
}

export type Spec = {
    -- The kind's id.
    id: string,
    -- EXE6's: blown away when popped, and back up only on a navi that isn't bubbled.
    blows: boolean,
    -- Hidden while its navi is off the field (and hidden again after its action); none: true (EXE4's 0x080E24A4
    -- tests neither).
    hides_off_field: boolean?,
    -- Where it sits on its navi, its offset in pixels: none, the look's attach point (EXE6's, EXE5's); EXE4's by its
    -- navi's number (0x080E2572, 0x080E2558 for an aura).
    offset: ((owner: Object, b: Barrier) -> (number, number))?,
    -- Field Y (depth) offset in pixels from its navi (added to both `y` and `z` so screen Y stays unchanged): none,
    -- `-2` (EXE4/5/6 `sub_80E0B8C`). EXE3 (`0x080EE148..0x080EE15A`) uses `0` for plain barriers/BubbleWrap (in front
    -- of the navi) and `-1` for auras (behind the navi).
    y_offset: ((owner: Object, b: Barrier) -> number)?,
    -- Once the fight is on it no longer runs while paused (EXE4's 0x080E24B6).
    stops_running_paused_in_fight: boolean?,
    -- Its sprite steps while the fight is on and paused too (EXE4's 0x080144BC); none: it doesn't (`sub_80E0AD4`).
    steps_paused: boolean?,
    -- Its spawn takes its navi's side alone, not its facing (EXE4's 0x080E2622).
    side_only: boolean?,
    -- Mirror its owner's per-console visibility (EXE3 `0x080EE184`: hides during Invis/mercy blink,
    -- but NOT during Mole `submerged` because `0x080B5328` hides MegaMan via `hidden_parts`, not `visible`).
    mirror_owner_visibility: boolean?,
}

export type Visual = {
    kind: Kind,
    -- `sub_80E0D98`: `b`'s visual on `navi`, which links it.
    spawn: (navi: Object, b: Barrier) -> Object?,
}

-- Its actions.
local UP, DOWN, BLOWN = 0, 4, 8
-- Blown away: 8 pixels a tick back (or forward, pushed that way: hit modifier bits 0x14) and 2.5 up the field, for
-- 20 ticks.
local BLOWN_SPEED, BLOWN_RISE, BLOWN_TICKS = -0x80000, -0x28000, 0x14
local PUSHED_FORWARD = 0x14
-- LifeAur's aura's part 6 (`timer_2000000`'s address as the parts word).
local PART_6 = 0x2000000

local function owner_of(me: Object): Object
    local owner = me.related1
    if not owner then
        error("a barrier's visual has no navi (sub_80E0B8C reads through a null pointer)")
    end
    return owner
end

-- The navi forgets it, if it is the one the navi links.
local function unlink(me: Object)
    local owner = me.related1
    if owner and owner.barrier_visual == me then
        owner.barrier_visual = nil
    end
end

-- Seen unless the viewer is blind to its side, shown with its navi, and (`field_check`) its navi on the field;
-- `hide_only`: only the hiding half (the update's second pass).
local function show(me: Object, owner: Object, hide_only: boolean, field_check: boolean, mirror_owner: boolean)
    if not hide_only then
        me.visible = true
    end
    if mirror_owner and not (owner.has_collision and owner:status("submerged")) then
        visibility.copy(me, owner)
    end
    visibility.hide_from_blind(me)
    if not (me.state :: State).shown then
        me.visible = false
    end
    if field_check and not field.valid(owner.panel_x, owner.panel_y) then
        me.visible = false
    end
end

local function go(me: Object, action: number)
    me:set_action(action)
end

-- `sub_80E0D38`: blown away from its navi (the next animation), for 20 ticks.
local function blown(me: Object)
    if me.phase_init == 0 then
        local vx = int.mul32(me.facing, BLOWN_SPEED)
        if bit32.btest((me.state :: State).pop_hit_mod, PUSHED_FORWARD) then
            vx = int.i32(-vx)
        end
        me.vel = Vec3.new(vx, BLOWN_RISE, me.vel.z)
        me.anim = me.anim + 1
        me.timer = BLOWN_TICKS
        me.phase_init = 4
    end
    local p, v = me.pos, me.vel
    me.pos = Vec3.new(p.x + v.x, p.y + v.y, p.z)
    local t = me.timer - 1
    me.timer = t
    if t > 0 then
        return
    end
    me.visible = false
    unlink(me)
    me:free()
end

-- `sub_801A7CC`: `b` on `navi`'s collision data.
function visual.raise_barrier(navi: Object, b: Barrier)
    navi:raise_barrier {
        behavior = b.behavior,
        hp = b.hp,
        threshold = b.threshold,
        timer = b.timer,
        weak_element = if b.weak then element.byte(b.weak) else 0,
    }
end

-- `sub_80E0DC0`: the visual is told to end (state 8: it frees itself at its next update, its link left as it is).
function visual.finish(v: Object)
    v:set_lifecycle("destroy")
end

function visual.make(spec: Spec): Visual
    local blows = spec.blows
    local field_check = spec.hides_off_field ~= false
    local mirror_owner = spec.mirror_owner_visibility == true

    -- `sub_80E0C74`: up while the navi links it and its barrier holds HP; down when it doesn't; (EXE6's) blown away
    -- when popped.
    local function up(me: Object, owner: Object)
        if owner.barrier_visual ~= me then
            return go(me, DOWN)
        end
        local c = owner.collision
        local barrier = c.barrier
        if barrier == "none" then
            go(me, DOWN)
        elseif blows and barrier == "popped" then
            (me.state :: State).pop_hit_mod = c.barrier_pop_hit_mod
            go(me, BLOWN)
        elseif c.barrier_hp == 0 then
            go(me, DOWN)
        end
    end

    -- `sub_80E0CAA`: going down (the next animation); back up when the barrier has HP again (and, EXE6's, its navi
    -- isn't bubbled); hidden at the end of the animation while the barrier stands; gone at it once the barrier is.
    local function down(me: Object, owner: Object)
        local b = (me.state :: State).barrier
        local look = b.look
        local c = owner.collision
        -- Barriers with no separate shatter animation (EXE3 `0c-04` anim 4: A6BE `0x080EE1C0`) vanish at once.
        if look.down_steps == 0 then
            if me.phase_init == 0 and b.down_sound then
                battle.play_sound(b.down_sound)
                me.phase_init = 4
            end
            if owner.barrier_visual == me and c.barrier ~= "none" then
                if c.barrier_hp ~= 0 and not (blows and owner:status("bubbled")) then
                    me.visible = true
                    battle.play_sound(b.sound)
                    go(me, UP)
                else
                    me.visible = false
                end
                return
            end
            if owner.barrier_visual == me then
                unlink(me)
            end
            me:free()
            return
        end
        if me.phase_init == 0 then
            me.anim = me.anim + 1
            if b.down_sound then
                battle.play_sound(b.down_sound)
            end
            me.phase_init = 4
        end
        -- (On the tick it starts down, its sprite still plays the barrier up, which loops.)
        local last_frame = if me.sprite.animation == look.anim + 1
            then me.sprite.steps >= look.down_steps
            else (me.sprite.steps > 0 and me.sprite.steps % look.up_steps == 0)
        if owner.barrier_visual == me and c.barrier ~= "none" then
            if c.barrier_hp ~= 0 and not (blows and owner:status("bubbled")) then
                me.anim = me.anim - 1
                me.visible = true
                battle.play_sound(b.sound)
                go(me, UP)
            elseif last_frame then
                me.visible = false
            end
            return
        end
        if last_frame then
            if owner.barrier_visual == me then
                unlink(me)
            end
            me:free()
        end
    end

    -- `sub_80E0B8C`: visibility; on its navi (unless blown away: then only the attach point's offset adds up), 2
    -- pixels up the field and lower; its action; visibility's hiding half again.
    local function tick(me: Object)
        local owner = owner_of(me)
        show(me, owner, false, field_check, mirror_owner)
        if spec.stops_running_paused_in_fight and battle.fighting() then
            me.run_while_paused = false
        end
        local b = (me.state :: State).barrier
        if not (blows and me.action == BLOWN) then
            local p = owner.pos
            local dy = if spec.y_offset then spec.y_offset(owner, b) * 0x10000 else -0x20000
            me.pos = Vec3.new(p.x, p.y + dy, p.z + dy)
        end
        local ax, ay
        if spec.offset then
            ax, ay = spec.offset(owner, b)
        else
            ax, ay = owner:attach_point(b.look.attach_point)
        end
        local p = me.pos
        me.pos = Vec3.new(p.x + ax * 0x10000, p.y, p.z + ay * 0x10000)
        local a = me.action
        if a == UP then
            up(me, owner)
        elseif a == DOWN then
            down(me, owner)
        elseif blows and a == BLOWN then
            blown(me)
        else
            error(string.format("a barrier's visual's action %#x reads past off_80E0C68", a))
        end
        if me.active and field_check then
            show(me, owner, true, field_check, mirror_owner)
        end
    end

    -- `sub_80E0B08`: the look; LifeAur's aura hides part 6 but on its MegaMan's own console; the rising sound; the
    -- first update at once.
    local function init(me: Object)
        local b = (me.state :: State).barrier
        local look = b.look
        local sprite = me.sprite
        sprite:load(look.sprite)
        sprite.shadow = "with_sprite"
        me.visible = true
        me.anim, me.anim_loaded = look.anim, look.anim
        sprite:set_animation(look.anim)
        sprite:step()
        sprite.palette = look.palette
        if b.hidden_unless_local_megaman then
            local owner = owner_of(me)
            local megaman = owner.actor_type == "player" and owner.ai_index == 0
            local function hidden_on(side: number): number
                return if megaman and owner.alliance == side then look.hidden_parts else PART_6
            end
            looks.by_console(sprite, "hidden_parts", hidden_on(0), hidden_on(1))
        else
            sprite.hidden_parts = look.hidden_parts
        end
        -- Keep the barrier visual's parts (such as LifeAura's "200" digits) unflipped on both consoles (`view.mirror XOR look.hflip = false`).
        looks.by_console(sprite, "hflip", false, true)
        battle.play_sound(b.sound)
        me:set_lifecycle("update")
        tick(me)
    end

    local kind = new.kind {
        id = spec.id,
        pool = "effect",
        state = { barrier = "record:barrier", shown = "bool", pop_hit_mod = "u8" },
        -- `sub_80E0AD4`: by state, then its sprite (but while the fight is on and paused).
        update = function(me: Object)
            local l = me.lifecycle
            if l == "init" then
                init(me)
            elseif l == "update" then
                tick(me)
            else
                -- sub_8016C9C
                me:free()
            end
            if not me.active then
                return
            end
            if spec.steps_paused or not (battle.fighting() and battle.paused()) then
                me:update_sprite_even_paused()
            end
        end,
    }

    -- `sub_80E0D98`: `b`'s visual on `navi`, which links it; it runs while paused too. (Spawned at the caller's
    -- registers; its init places it.)
    local function spawn(navi: Object, b: Barrier): Object?
        local o = battle.spawn(kind, Vec3.zero)
        if not o then
            return nil
        end
        o.alliance = navi.alliance
        if not spec.side_only then
            o.flip = navi.flip
        end
        o.related1 = navi
        navi.barrier_visual = o
        o.run_while_paused = true
        local s = o.state :: State
        s.barrier, s.shown = b, true
        return o
    end

    return { kind = kind, spawn = spawn }
end

return visual
