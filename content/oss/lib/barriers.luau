--!strict
-- The engine uses nonzero IDs for active shields. The ROM's LifeAura is 0.
local controller = require("@exelib/barriers/controller")
local visual = require("@exelib/barriers/visual")
local barrier_visual = require("../objects/barrier_visual")
local api = require("../rules/api")
local element = require("@exelib/element")

local ids: { [string]: number } = {
    barrier = 4, bblwrap1 = 8, bblwrap2 = 12, bblwrap3 = 16, leafshld = 20,
    lifeaura = 24, aquaaura = 28, fireaura = 32, woodaura = 36,
}

local function wrap_rule(id: number, ticks: number)
    return {
        id = id, wind_pops = false, bubble = true, elec_pops = false,
        regrow = true, regrow_ticks = ticks, regrow_hp = 1,
        regrow_blocked_by_status = false, threshold_aura = false,
    }
end

local barriers = {}
barriers.types = {
    { id = ids.barrier, wind_pops = false, threshold_aura = false },
    wrap_rule(ids.bblwrap1, 240),
    wrap_rule(ids.bblwrap2, 180),
    wrap_rule(ids.bblwrap3, 120),
    { id = ids.leafshld, wind_pops = false, threshold_aura = false, heals_owner = true },
    { id = ids.lifeaura, wind_pops = false, threshold_aura = true },
    { id = ids.aquaaura, wind_pops = false, threshold_aura = true },
    { id = ids.fireaura, wind_pops = false, threshold_aura = true },
    { id = ids.woodaura, wind_pops = false, threshold_aura = true },
}

local UP = asset.sound("barrier")
local WRAP = asset.sound("bubble-wrap")
local POP = asset.sound("bubble-pop")
local AURA = asset.sprite("aura")

local function look(sprite: SpriteAsset, up: number, down: number, palette: number?, hidden: number?)
    return {
        sprite = sprite, anim = 0, palette = palette or 0,
        attach_point = 0, hidden_parts = hidden or 0, up_steps = up, down_steps = down,
    }
end

local function shield(b: Barrier): Barrier
    return new.record("barrier", b)
end

local function wrap(id: string): Barrier
    return shield {
        id = id, behavior = "bubble", hp = 1, threshold = 0, timer = 0xFFFF, weak = "elec",
        look = look(asset.sprite("bubble-wrap"), 46, 6), sound = WRAP, down_sound = POP,
    }
end

local function aura(id: string, threshold: number, palette: number, hidden: number, weak: string?): Barrier
    return shield {
        id = id, behavior = "plain", hp = 1, threshold = threshold, timer = 1800, weak = weak,
        look = look(AURA, 9, 19, palette, hidden), sound = UP,
    }
end

barriers.basic = shield {
    id = "barrier", behavior = "plain", hp = 1, threshold = 0, timer = 0xFFFF,
    look = look(asset.sprite("barrier"), 22, 0), sound = UP,
}
barriers.leafshld = shield {
    id = "leafshld", behavior = "plain", hp = 1, threshold = 0, timer = 0xFFFF, weak = "fire",
    look = look(asset.sprite("leaf-shield"), 30, 0), sound = UP,
}
barriers.bblwrap1 = wrap("bblwrap1")
barriers.bblwrap2 = wrap("bblwrap2")
barriers.bblwrap3 = wrap("bblwrap3")
barriers.lifeaura = aura("lifeaura", 100, 0, 0x01C00000, nil)
barriers.aquaaura = aura("aquaaura", 10, 3, 0x00E00000, "elec")
barriers.fireaura = aura("fireaura", 40, 1, 0x01600000, "aqua")
barriers.woodaura = aura("woodaura", 80, 2, 0x01A00000, "fire")

function barriers.clear(navi: Object)
    local old = navi.barrier_visual
    if old then
        visual.finish(old)
        navi.barrier_visual = nil
    end
    navi.collision.barrier = "none"
end

function barriers.clear_bubble(navi: Object)
    if navi.collision.bubble then
        barriers.clear(navi)
    end
end

local ctrl = controller.make {
    id = "barrier-controller",
    raise = function(navi: Object, b: Barrier)
        barriers.clear(navi)
        api.state(navi.alliance).stealth = 0
        navi:set_status_timer("flash", 0)
        navi:set_status("invisible", false)
        navi:set_status("flashing", false)
        navi:set_status_timer("submerged", 0)
        navi:set_status("submerged", false)
        local stats = battle.navi(navi.alliance)
        if stats.iron_ticks > 0 then
            stats.iron_ticks = 0
            navi:set_status("iron_body", false)
            navi.sprite.palette = 4 * navi.alliance
        end
        navi.visible = true
        navi:raise_barrier {
            id = assert(ids[assert(b.id)]), behavior = b.behavior,
            hp = b.hp, threshold = b.threshold, timer = b.timer,
            weak_element = if b.weak then element.byte(b.weak) else 0,
        }
        barrier_visual.spawn(navi, b)
    end,
}

barriers.controller = ctrl.kind
barriers.hook = ctrl.hook

return barriers
