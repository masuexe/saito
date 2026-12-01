--!strict
-- EXE2's 10 Barriers & Auras (`col+0x06`, AE2E `0x080834FE` & `0x080BD64C`):
--   0x04 : Barrier   (1-hit full absorb)
--   0x08 : BblWrap   (1-hit full absorb, regrows after 180f, shattered & pierced permanently by Elec)
--   0x0C : LeafShld  (1-hit full absorb, heals owner by absorbed hit amount)
--   0x10 : AquaAura  (threshold 10, weak = "elec")
--   0x14 : FireAura  (threshold 40, weak = "aqua")
--   0x18 : WoodAura  (threshold 80, weak = "fire")
--   0x1C : ElecAura  (threshold 100, weak = "wood")
--   0x20 : LifeAur1  (threshold 100)
--   0x24 : LifeAur2  (threshold 150)
--   0x28 : LifeAur3  (threshold 200)
-- All 10 have infinite duration (`timer = 0xFFFF`), are NEVER stripped by Wind/Fan/Tornado/Twister,
-- and use sprite `"barrier-aura"` (`10-50`, 1 anim `0:42L`, 6 palettes `0..5`).

local barrier_visual = require("../objects/barrier_visual")
local common_controller = require("@exelib/barriers/controller")
local common_visual = require("@exelib/barriers/visual")
local element = require("@exelib/element")

local barriers = {}

local SPRITE = asset.sprite("barrier-aura")
local SOUND = asset.sound("barrier")
local BUBBLE_SOUND = asset.sound("bubble")
local BUBBLE_POP_SOUND = asset.sound("bubble-pop")
local NO_TIMER = 0xFFFF

local BARRIER_IDS: { [string]: number } = {
    barrier = 0x04,
    bblwrap = 0x08,
    leafshld = 0x0C,
    aquaaura = 0x10,
    fireaura = 0x14,
    woodaura = 0x18,
    elecaura = 0x1C,
    lifeaur1 = 0x20,
    lifeaur2 = 0x24,
    lifeaur3 = 0x28,
}

local function make_look(palette: number)
    return {
        sprite = SPRITE,
        anim = 0,
        palette = palette,
        attach_point = 0,
        hidden_parts = 0,
        up_steps = 42,
        down_steps = 0,
    }
end

local function barrier(b: Barrier): Barrier
    return new.record("barrier", b)
end

-- 0x04: Barrier (Chip 112 & Shield/HubStyle FirstBarrier; absorbs 100% of any single hit).
barriers.barrier = barrier {
    id = "barrier",
    behavior = "plain",
    hp = 1,
    threshold = 0,
    timer = NO_TIMER,
    look = make_look(0),
    sound = SOUND,
}

-- 0x08: BblWrap (Chip 163; 1-hit, regrows after 180f, permanently broken & pierced by Elec).
barriers.bblwrap = barrier {
    id = "bblwrap",
    behavior = "bubble",
    hp = 1,
    threshold = 0,
    timer = NO_TIMER,
    weak = "elec",
    look = make_look(2),
    sound = BUBBLE_SOUND,
    down_sound = BUBBLE_POP_SOUND,
}

-- 0x0C: LeafShld (Chip 164; 1-hit, heals owner by absorbed damage via `heals_owner = true`).
barriers.leafshld = barrier {
    id = "leafshld",
    behavior = "plain",
    hp = 1,
    threshold = 0,
    timer = NO_TIMER,
    look = make_look(4),
    sound = SOUND,
}

-- 0x10: AquaAura (Chip 165; threshold 10, weak to Elec).
barriers.aquaaura = barrier {
    id = "aquaaura",
    behavior = "plain",
    hp = 1,
    threshold = 10,
    timer = NO_TIMER,
    weak = "elec",
    look = make_look(2),
    sound = SOUND,
}

-- 0x14: FireAura (Chip 166; threshold 40, weak to Aqua).
barriers.fireaura = barrier {
    id = "fireaura",
    behavior = "plain",
    hp = 1,
    threshold = 40,
    timer = NO_TIMER,
    weak = "aqua",
    look = make_look(1),
    sound = SOUND,
}

-- 0x18: WoodAura (Chip 167; threshold 80, weak to Fire/Heat).
barriers.woodaura = barrier {
    id = "woodaura",
    behavior = "plain",
    hp = 1,
    threshold = 80,
    timer = NO_TIMER,
    weak = "fire",
    look = make_look(4),
    sound = SOUND,
}

-- 0x1C: ElecAura (Chip 168; threshold 100, weak to Wood).
barriers.elecaura = barrier {
    id = "elecaura",
    behavior = "plain",
    hp = 1,
    threshold = 100,
    timer = NO_TIMER,
    weak = "wood",
    look = make_look(3),
    sound = SOUND,
}

-- 0x20: LifeAur1 (Chip 169; threshold 100, no elemental weakness).
barriers.lifeaur1 = barrier {
    id = "lifeaur1",
    behavior = "plain",
    hp = 1,
    threshold = 100,
    timer = NO_TIMER,
    look = make_look(0),
    sound = SOUND,
}

-- 0x24: LifeAur2 (Chip 170; threshold 150, no elemental weakness).
barriers.lifeaur2 = barrier {
    id = "lifeaur2",
    behavior = "plain",
    hp = 1,
    threshold = 150,
    timer = NO_TIMER,
    look = make_look(0),
    sound = SOUND,
}

-- 0x28: LifeAur3 (Chip 171 & LifeAura3 PA; threshold 200, no elemental weakness).
barriers.lifeaur3 = barrier {
    id = "lifeaur3",
    behavior = "plain",
    hp = 1,
    threshold = 200,
    timer = NO_TIMER,
    look = make_look(0),
    sound = SOUND,
}

function barriers.raise(navi: Object, b: Barrier, keep_old: boolean?)
    navi:raise_barrier {
        id = if b.id then BARRIER_IDS[b.id] else nil,
        behavior = b.behavior,
        hp = b.hp,
        threshold = b.threshold,
        timer = b.timer,
        weak_element = if b.weak then element.byte(b.weak) else 0,
    }
    local old = navi.barrier_visual
    if old and not keep_old then
        common_visual.finish(old)
    end
    barrier_visual.spawn(navi, b)
end

function barriers.action(id: string, b: Barrier): Action
    return new.action {
        id = id,
        update = function(me: Object)
            barriers.raise(me, b)
            me:exit_attack()
        end,
    }
end

barriers.controller = common_controller.make {
    id = "barriers/controller",
    raise = function(navi: Object, b: Barrier)
        barriers.raise(navi, b)
    end,
}

return barriers
