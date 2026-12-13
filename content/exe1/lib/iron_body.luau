--!strict
-- Act00_SetIronBody (AREE 080574A4) and Act00_IronBodyExpire (08057120).
local stealth = require("./stealth")
local SOUND = asset.sound("iron-body")
local iron = {}

function iron.apply(user: Object)
    -- Act00_SetIronBody (0x080574A8) calls 0x080575FC first: clear Stealth/Barrier and restore visibility.
    stealth.clear_all(user)
    battle.navi(user.alliance).iron_ticks = 1800
    user:set_status("iron_body", true)
    user.sprite.palette = 3 + 4 * user.alliance
    user.ticked = true
    battle.play_sound(SOUND)
end

function iron.tick(side: number, user: Object)
    local stats = battle.navi(side)
    if stats.iron_ticks == 0 or battle.dimmed() then
        return
    end
    stats.iron_ticks -= 1
    if stats.iron_ticks == 0 then
        user:set_status("iron_body", false)
        stealth.invis(user, 60)
    end
end

function iron.palette(side: number, _user: Object): number?
    if battle.navi(side).iron_ticks > 0 then
        return 3 + 4 * side
    end
    return nil
end

return iron
