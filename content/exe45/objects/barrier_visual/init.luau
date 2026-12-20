--!strict
-- EXE4's barrier visual (effect object 7, 0x080E2418: EXE5's and EXE6's code, @exelib/barriers/visual, with EXE4's
-- differences): it sits on its navi and follows the navi's barrier (the collision data's): up, it shows; worn down,
-- it goes down (and comes back up when the barrier has HP again); with the barrier gone, it goes. The navi links it
-- (`barrier_visual`: EXE4's object +0x50, which 0x08012DEC clears with the barrier), and hides and shows it with
-- itself (its `shown`, +0x0C). As EXE5's: no blown action (wind takes EXE4's barrier away at once). EXE4's own: no
-- test of its navi's being on the field (0x080E24A4), its sprite stepped paused or not (0x080144BC), running while
-- paused only until the fight starts, placed by a table of offsets by its navi's number (NaviStats +0x23: 0x080E2572,
-- or 0x080E2558 for an aura, type 6 on), not an attach point, and its spawn (0x080E2622) taking its navi's side
-- alone. Its looks' parts another navi than MegaMan hides (0x080E247A: 0x02000000) no netbattle reaches.

local attachment = require("./attachment")
local common = require("@exelib/barriers/visual")

local visual = {}

-- BR4J 0x080AB56C (barrier type >= 6, auras) and 0x080AB59A (barrier type < 6):
-- signed (forward, height) pixel offsets by NaviStats +0x23, keeping reserved rows 13 and 14.
local AURA_OFFSETS = {
    [0] = { 0, 0 }, { 0, 8 }, { 0, 0 }, { 0, 16 }, { 0, 6 }, { 0, 8 },
    { 0, 8 }, { 0, 0 }, { 0, 8 }, { 0, 16 }, { 3, 8 }, { 0, 0 },
    { 0, 10 }, { 0, 0 }, { 0, 0 }, { 0, 12 }, { 0, 32 }, { 0, 24 },
    { 0, 14 }, { 3, 0 }, { 0, 16 }, { 0, 14 }, { 0, 13 },
}
local BARRIER_OFFSETS = {
    [0] = { 0, 0 }, { 0, 8 }, { 0, 0 }, { 0, 16 }, { 0, 0 }, { 0, 8 },
    { 0, 8 }, { 0, 0 }, { 0, 8 }, { 0, 12 }, { 3, 0 }, { 0, 0 },
    { 0, 10 }, { 0, 0 }, { 0, 0 }, { 0, 12 }, { 0, 20 }, { 0, 24 },
    { 0, 10 }, { 3, -3 }, { 0, 16 }, { 0, 12 }, { 0, 13 },
}

local made = common.make {
    id = "barrier-visual",
    blows = false,
    hides_off_field = false,
    -- BR4J 0x080AB518..0x080AB54A: x uses ActorSideSign (1 - 2 * alliance), independent of flip.
    offset = function(owner: Object, b: Barrier): (number, number)
        local table = if b.threshold > 0 then AURA_OFFSETS else BARRIER_OFFSETS
        local o = table[attachment.navi_index(owner)]
        return (1 - 2 * owner.alliance) * o[1], o[2]
    end,
    stops_running_paused_in_fight = true,
    steps_paused = true,
    side_only = true,
}

visual.kind = made.kind

-- 0x080E2622: `b`'s visual on `navi`, which links it; it runs while paused (until the fight starts) and shows with
-- its navi. (Spawned at the caller's registers; its init places it.)
visual.spawn = made.spawn

return visual
