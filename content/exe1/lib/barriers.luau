--!strict
-- EXE1 shared Barrier helper (id = 0x04: 1-hit barrier ignoring damage threshold, `threshold_aura = false`).

local controller = require("@exelib/barriers/controller")
local barrier_visual = require("../objects/barrier_visual")

local barriers = {}

barriers.basic = new.record("barrier", {
    id = "barrier",
    behavior = "plain",
    hp = 1,
    threshold = 0,
    timer = 0xFFFF,
    look = {
        sprite = asset.sprite("barrier"),
        anim = 0,
        palette = 0,
        attach_point = 0,
        hidden_parts = 0,
        up_steps = 12,
        down_steps = 0,
    },
    sound = asset.sound("barrier"),
})

function barriers.raise(navi: Object, b: Barrier, _initial: boolean?)
    navi:raise_barrier {
        id = 0x04,
        behavior = "plain",
        hp = b.hp,
        threshold = b.threshold,
        timer = b.timer,
        weak_element = 0,
    }
    if not navi.barrier_visual then
        barrier_visual.spawn(navi, b)
    end
end

local ctrl = controller.make {
    id = "barrier-controller",
    raise = function(navi: Object, b: Barrier)
        barriers.raise(navi, b, false)
    end,
}

barriers.controller = ctrl.kind
barriers.hook = ctrl.hook

return barriers
