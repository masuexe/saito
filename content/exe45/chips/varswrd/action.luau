--!strict
-- BR4J 080B6B5A / 080B762C: use the swing the navi moved into range for.

local common = require("@exelib/varswrd/action")
local operation = require("../../rules/operation")

local action = {}

local GAME: VarSwordGame = {
    sound = asset.sound("sword-command"),
    auto_pick = function(me: Object): number
        return operation.sword_pick(me.alliance)
    end,
    waits = function(me: Object): boolean
        return battle.navi(me.alliance).form.id == "protosoul"
    end,
}

-- VarSwrd's (and NeoVari's) action: its sequences and what they give.
function action.action(spec: VarSwordSpec): Action
    return common.make(spec, GAME)
end

return action
