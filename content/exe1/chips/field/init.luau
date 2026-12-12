--!strict
local dim = require("../lib/dim")
local summons = require("@self/summons")
local objects = require("@self/objects")

return {
    timebom1 = dim.standard({ "E", "G", "J", "L", "Q" }, 1, "null", 80, summons.bomb(1)),
    timebom2 = dim.standard({ "C", "F", "J", "L", "S" }, 2, "null", 120, summons.bomb(2)),
    timebom3 = dim.standard({ "A", "B", "G", "O", "P" }, 3, "null", 160, summons.bomb(3)),
    candle1 = dim.standard({ "C", "F", "I", "P", "S" }, 1, "null", 0, summons.candle(1)),
    candle2 = dim.standard({ "B", "E", "G", "J", "L" }, 2, "null", 0, summons.candle(2)),
    candle3 = dim.standard({ "A", "D", "H", "K", "M" }, 3, "null", 0, summons.candle(3)),
    anubis = dim.standard({ "C", "L", "N", "Q", "T" }, 4, "null", 0, summons.anubis),
    remobit1 = dim.standard({ "A", "C", "F", "N", "O" }, 0, "elec", 80, summons.relay(1)),
    remobit2 = dim.standard({ "B", "D", "E", "H", "I" }, 0, "elec", 100, summons.relay(2)),
    remobit3 = dim.standard({ "G", "J", "K", "P", "Q" }, 0, "elec", 120, summons.relay(3)),
    icecube = dim.standard({ "A", "C", "I", "L", "M" }, 1, "aqua", 0, objects.ice),
    rockcube = dim.standard({ "B", "E", "G", "M", "O" }, 2, "null", 0, objects.rock),
    mine1 = dim.standard({ "G", "H", "M", "N", "P" }, 1, "null", 160, objects.mine(1)),
    mine2 = dim.standard({ "C", "E", "G", "J", "L" }, 2, "null", 180, objects.mine(2)),
    mine3 = dim.standard({ "A", "B", "O", "R", "T" }, 3, "null", 200, objects.mine(3)),
}
