--!strict
-- OV0 0x0206E798 converts held B to a shot request and released B
-- to a charge. At 0x8000 this character jumps straight to tier two.
local buster = require("./weapons/buster")
local lock = require("../../lib/ss_lock")
local projectile = require("../../lib/projectile")
local shield = require("./weapons/shield")
local ready = asset.sound("ss-ready")

local star = {}
local FULL = { 111, 91, 71, 51, 31, 26 }

local normal = buster.make_action(
    "ss-buster",
    function(_me: Object): ProjectileVariant
        return projectile.variants.buster
    end,
    function(me: Object): number
        return math.max(me:buster_damage(), 1)
    end,
    true,
    asset.sound("ss-buster")
)

local charged = buster.make_action(
    "ss-charge-shot",
    function(_me: Object): ProjectileVariant
        return projectile.variants.charged_full
    end,
    function(me: Object): number
        return math.max(me:buster_damage(), 1) * 6
    end,
    false,
    asset.sound("ss-charge-shot")
)

local form: FormDef = {
    sprite = asset.sprite("ssrockman"),
    element = "null",
    buster_bonus = 0,
    palette = 0,
    idle_anim = 1,
    change = new.action {
        id = "ss-entry",
        update = function(me: Object, _s: any)
            me:exit_attack()
        end,
    },
    weapons = {
        buster = new.weapon {
            id = "ss-buster",
            charge_ticks = FULL,
            held = true,
            setup = function(_me: Object): Action
                return normal
            end,
        },
        charge_shot = new.weapon {
            id = "ss-charge-shot",
            half_charge_ticks = FULL,
            charge_ticks = FULL,
            setup = function(me: Object): Action
                me.charged = 2
                return charged
            end,
        },
        back_special = shield,
    },
    traits = { "ignores_b" },
}
star.form = form

local function clear(me: Object)
    me.charge_counter, me.charge_level, me.charge_source = 0, 0, 0
end

function star.input(side: number, me: Object)
    if battle.dimmed() or battle.over() then
        return
    end
    local locked = lock.input(side, me)
    if not me:navi_state("controllable") or me:navi_state("no_charge") then
        clear(me)
        return
    end
    if me:pressed("y") and me.back_special_cooldown == 0 then
        me:set_request("back_special", true)
    end
    if me:request("chip") or me:request("back_special") then
        clear(me)
        return
    end
    if me:held("b") then
        local full = me.charge_level == 3
        if full then
            me:set_request("charged_shot", true)
        else
            me:set_request("buster", true)
        end
        clear(me)
        return
    end
    if locked then
        clear(me)
        return
    end
    local limit = FULL[math.min(battle.navi(side).charge, 5) + 1]
    local count = math.min(limit, me.charge_counter + 1)
    if count == limit and me.charge_counter < limit then
        battle.play_sound(ready)
    end
    me.charge_source = 2
    me.charge_counter = count
    me.charge_level = if count == limit then 3 elseif count > 10 then 1 else 0
end

return star
