--!strict
-- navi+0x0D (`1` = Invis1..3, `2` = Dropdown, `3` = Popup).
local api = require("../rules/api")
local barriers = require("./barriers")
local stealth = {}
local DROP, POP = 2, 3
local MERCY_TICKS = 78
local INVIS = asset.sound("invisible")

function stealth.clear_all(user: Object)
    barriers.clear(user)
    api.state(user.alliance).stealth = 0
    user:set_status_timer("flash", 0)
    user:set_status("invisible", false)
    user:set_status("flashing", false)
    user:set_status_timer("submerged", 0)
    user:set_status("submerged", false)
    local stats = battle.navi(user.alliance)
    if stats.iron_ticks > 0 then
        stats.iron_ticks = 0
        user:set_status("iron_body", false)
        user.sprite.palette = 4 * user.alliance
    end
    user.visible = true
end

function stealth.clear(user: Object)
    local s = api.state(user.alliance)
    if s.stealth == POP or s.stealth == DROP then
        if user:status_timer("flash") > MERCY_TICKS then
            user:set_status_timer("flash", 0)
            user:set_status("flashing", false)
        end
        user:set_status("invisible", false)
        user:set_status_timer("submerged", 0)
        user:set_status("submerged", false)
        user.visible = true
    end
    s.stealth = 0
end

function stealth.chip_used(side: number, user: Object)
    if api.state(side).stealth == DROP then
        stealth.clear(user)
    end
end

function stealth.tick(side: number, user: Object)
    local st = api.state(side).stealth
    if (st ~= DROP and st ~= POP) or battle.dimmed() then
        return
    end
    if st == DROP then
        if user:status("using_action") then
            stealth.clear(user)
        end
        return
    end
    if user:status("using_action") then
        if user:status_timer("flash") > MERCY_TICKS then
            user:set_status_timer("flash", 0)
            user:set_status("flashing", false)
        end
        user:set_status("invisible", false)
    else
        if user:status_timer("flash") <= 1 then
            user:set_status_timer("flash", 0xFFFF)
        end
        user:set_status("invisible", true)
    end
end

function stealth.invis(user: Object, ticks: number)
    stealth.clear_all(user)
    user:set_status_timer("flash", ticks)
    user:set_status("invisible", true)
    battle.play_sound(INVIS)
end

function stealth.dropdown(user: Object)
    stealth.invis(user, 0xFFFF)
    api.state(user.alliance).stealth = DROP
    user.ticked = true
end

function stealth.popup(user: Object)
    stealth.clear_all(user)
    user:set_status_timer("flash", 0xFFFF)
    user:set_status("invisible", true)
    api.state(user.alliance).stealth = POP
    user.ticked = true
    battle.play_sound(INVIS)
end

return stealth
