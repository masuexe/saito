--!strict
-- navi+0x0D. Only timed Invis survives Act00_TurnReset. Keep mercy
-- invincibility independent when clearing Popup at the Custom screen.
local api = require("../rules/api")
local stealth = {}
local DROP, POP = 2, 3
local INVIS = asset.sound("invisible")

function stealth.clear(user: Object)
    local s = api.state(user.alliance)
    if s.stealth == POP then
        user:set_status_timer("submerged", 0)
        user:set_status("submerged", false)
    elseif s.stealth == DROP then
        user:set_status_timer("flash", 0)
        user:set_status("invisible", false)
    end
    s.stealth = 0
end

function stealth.chip_used(side: number, user: Object)
    if api.state(side).stealth == DROP then
        stealth.clear(user)
    end
end

function stealth.invis(user: Object, ticks: number)
    stealth.clear(user)
    user:set_status_timer("flash", ticks)
    user:set_status("invisible", true)
    battle.play_sound(INVIS)
end

function stealth.dropdown(user: Object)
    stealth.invis(user, 0xFFFF)
    api.state(user.alliance).stealth = DROP
end

function stealth.popup(user: Object)
    stealth.clear(user)
    user:set_status_timer("flash", 0)
    user:set_status("invisible", false)
    user:set_status_timer("submerged", 0xFFFF)
    user:set_status("submerged", true)
    api.state(user.alliance).stealth = POP
    battle.play_sound(INVIS)
end

return stealth
