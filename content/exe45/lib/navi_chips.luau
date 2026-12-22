--!strict
-- BR4J navi chip controllers use actor 68 for the user's warp.
-- 080ABD4A selects the old effect 0C only on an EXE4 link.

local layers = require("../objects/idle_layers")
local common = require("@exelib/navi_chips/controller")
local looks = require("@exelib/looks")

local navi_chips = {}

type Step = NaviChipStep

-- The courses (by phase): the user warps out (31 ticks), the navi, then a wait (31) and the user warping back in (31):
-- NumbrMan's (0x080E2F08), FireMan's, GutsMan's, AquaMan's.
navi_chips.LONG = { { wait = 0x1E, warp = "out" }, "navi", { wait = 0x1E }, { wait = 0x1E, warp = "in" } } :: { Step }
-- The same without the wait: effect #0x42's (0x080E6A60: SerchMan's, ThunMan's, ProtoMan's, DeltaRay's, MetalMan's
-- and JunkMan's).
navi_chips.SHARED = { { wait = 0x1E, warp = "out" }, "navi", { wait = 0x1E, warp = "in" } } :: { Step }
-- No warp back: Roll's (0x080E54A0), who brings her user back herself.
navi_chips.RETURNED = { { wait = 0x1E, warp = "out" }, "navi" } :: { Step }
-- The short course (TopMan's 0x080E2B9C and its copies): the user warps out, 11 ticks, the navi, 21 ticks after it
-- left, the undim with the user warping back in.
navi_chips.SHORT = { out = 10, after = 20 } :: NaviChipShortCourse

-- A player's warp plays out over MegaMan's warp out or in (animation 4 or 3: 4 of his sprite's steps either way, every
-- soul's alike); another actor's shows no sprite, which ends after a step.
local WARP_STEPS, NO_SPRITE_STEPS = 4, 1

type WarpState = {
    -- Out (1) or back in (0): Param4.
    out: boolean,
}

-- 08093F74: hide the user on departure and restore it at the end of arrival.
local function warp_tick(me: Object)
    local s = me.state :: WarpState
    local navi = me.related1 :: Object
    local player = navi.actor_type == "player"
    if me.phase_init == 0 then
        if s.out then
            if player then
                dimming.hide_user(navi)
            else
                dimming.hide_actor(navi)
            end
        end
        me.phase_init = 4
    end
    if me.sprite.steps >= (if player then WARP_STEPS else NO_SPRITE_STEPS) then
        layers.remove_copy_layer(me)
        me.visible = false
        if not s.out then
            if player then
                dimming.show_user(navi)
            else
                dimming.show_actor(navi)
            end
        end
        me:set_lifecycle("destroy")
    end
    me:update_sprite_while_dimmed()
end

local function warp_init(me: Object)
    local navi = me.related1 :: Object
    if navi.actor_type == "player" then
        local sprite = me.sprite
        looks.load_like(sprite, navi)
        sprite.shadow = "ground"
        me.visible = true
        me.pos = navi.pos
        sprite.palette = navi.sprite.palette
        sprite:set_flip(bit32.bxor(me.alliance, me.flip))
        me.anim = if (me.state :: WarpState).out then 4 else 3
        me.anim_loaded = 0xFF
        layers.equip_copy(me)
    end
    me:set_lifecycle("update")
    warp_tick(me)
end

navi_chips.warp_kind = new.kind {
    id = "navi-chip-warp",
    pool = "actor",
    state = { out = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            warp_init(me)
        elseif l == "update" then
            warp_tick(me)
        else
            me:free()
        end
    end,
}

-- 08093FD8: the copy keeps a link to the player.
function navi_chips.warp(side: number, out: boolean)
    local navi = battle.player(side)
    local o = battle.spawn(navi_chips.warp_kind, Vec3.zero)
    if not o then
        return
    end
    if not navi then
        error("a navi chip's user warps, but its side has no navi (0x08093FD8 reads through a null pointer)")
    end
    o.alliance = side
    o.related1 = navi
    ;(o.state :: WarpState).out = out
end

-- A DS navi chip's damage by the field's holes (formula 23 on, 0x08019518): its row's entry 10 less the holes (ten at
-- most), as a count formula's `by_count` (the row reversed).
function navi_chips.by_holes(row: { number }): { number }
    local out = {}
    for i = #row, 1, -1 do
        table.insert(out, row[i])
    end
    return out
end

-- The Roll chips' spawner (0x080E5516): unless the battle is dimmed, the other side's armed AntiRecv (its defensive-
-- chip record's chip, 0x93) springs instead of `hook`: the trap's mark over the user, the record spent, and
-- AntiRecv's counterattack against the user, three times half the chip's damage word (0x080E556C), which starts the
-- side's dimming with no cut-in (`sub_800BF16`).
function navi_chips.anti_recovery(
    hook: (user: Object, spec: DimmingChipSpec) -> Object?
): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        if not battle.dimmed() then
            local trap = battle.linked(bit32.bxor(user.alliance, 1)).chip
            if trap and trap.trap == "anti_recovery" then
                local base = bit32.band(spec.damage, 0x3FFF)
                if bit32.btest(spec.damage, 0x8000) then
                    base *= 2
                end
                local damage = int.u32(bit32.rshift(base, 1) * 3)
                local c = navi_chip.spring_anti_recovery(user, damage, true)
                dimming.start(user.alliance, true, c, user, nil)
                -- (The dimming handler then finds the side's dimming registered and leaves it, its telop
                -- AntiRecv's: the hook hands it no controller to register.)
                return nil
            end
        end
        return hook(user, spec)
    end
end

export type Spec = {
    -- The controller kind's id and the navi's name (for the errors past its tables).
    id: string,
    name: string,
    -- The navi for the controller's user, with the damage word (bonus included); nil if it couldn't come. (None for
    -- a chip with its own course.)
    spawn: ((controller: Object, user: Object, damage: number) -> Object?)?,
    -- Its course: steps by phase (`navi_chips.LONG`, `SHARED`, `RETURNED`), the short one (`SHORT`), or the chip's
    -- own (PrixPowr's: @exelib/navi_chips/controller's `course`).
    steps: { Step }?,
    short: NaviChipShortCourse?,
    course: ((controller: Object) -> ())?,
}

-- A chip's controller kind and its `dimming` hook.
function navi_chips.controller(spec: Spec): NaviChipController
    return common.make {
        id = spec.id,
        name = spec.name,
        spawn = spec.spawn,
        steps = spec.steps,
        short = spec.short,
        course = spec.course,
        -- EXE4's AntiNavi (0x08008F80) checks no chip-number block or navi flag:
        -- every chip whose controller runs through it (including Standard Navi
        -- summons RollAro1-3, GutPnch1-3, HawkCut1-3) triggers AntiNavi.
        navi_block = true,
        -- The user's side's navi warps (0x08093FD8).
        warp = function(c: Object, out: boolean)
            navi_chips.warp(c.alliance, out)
        end,
    }
end

return navi_chips
