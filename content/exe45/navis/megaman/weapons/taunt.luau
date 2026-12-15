--!strict
-- MegaMan's taunt (`megaman/taunt`), shared with EXE4 for BugChain compatibility.

local attachment = require("../../../objects/attachment")
local taunt_sprite = asset.sprite("taunt")

local taunt = {}

local TAUNT, RECOVER = 0x0, 0x4
local MARK = attachment.look { sprite = taunt_sprite, palette = 0, lift = 1 }
local SOUND = asset.sound("shield")

type State = { timer: number }

local function taunting(me: Object, s: State)
    if me.step_init == 0 then
        me:set_animation(0x12)
        me:set_status("using_action", true)
        me.step_init = 4
        s.timer = 0
    end
    if s.timer == 1 then
        battle.play_sound(SOUND)
        attachment.attach(me, MARK, "related", 0)
        if battle.link() then
            local other = battle.player(1 - me.alliance)
            if other then
                other:set_request("anger", true)
            end
        end
    end
    s.timer += 1
    if s.timer > 4 then
        me.step = RECOVER
        me.step_init = 0
    end
end

local function recover(me: Object, s: State)
    if me.step_init == 0 then
        s.timer = 10
        me.step_init = 4
    end
    s.timer -= 1
    if s.timer < 0 then
        me.related1 = nil
        me:exit_attack()
    end
    if not me:can_move() then
        return
    end
    local dir = me:held_direction()
    if dir == 0 or me:step_target(dir) == nil then
        return
    end
    me.related1 = nil
    me:exit_attack()
    me:start_move(dir)
end

taunt.action = new.action {
    id = "megaman/taunt/action",
    state = { timer = "i16" },
    update = function(me: Object, s: State)
        local step = me.step
        if step == TAUNT then
            taunting(me, s)
        elseif step == RECOVER then
            recover(me, s)
        else
            error(string.format("taunt phase %#x reads past its phase table", step))
        end
    end,
}

function taunt.setup(navi: Object): Action
    navi.attack_damage = 0
    navi.attack_element = 0
    navi.charged = 0
    navi.extra = 0
    navi.hit_param = 0
    navi.attack_lockout = 0
    return taunt.action
end

taunt.weapon = new.weapon {
    id = "megaman/taunt",
    charge_ticks = { 180, 180, 180, 180, 180, 60 },
    setup = taunt.setup,
}

return taunt
