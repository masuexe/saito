--!strict
local dim = require("../lib/dim")
local summons = require("@self/summons")
local cloud = require("@self/cloud")
local dynamite = require("@self/dynamite")
local lockon = require("@self/lockon")
local snake = require("@self/snake")
local drain = require("@self/mosquito")
local objects = require("@self/objects")

return {
    dynamyt1 = dim.standard({ "B", "G", "O", "Q", "S" }, 2, "null", 100, dynamite(1)),
    dynamyt2 = dim.standard({ "A", "C", "K", "M", "N" }, 2, "null", 120, dynamite(2)),
    dynamyt3 = dim.standard({ "G", "K", "M", "O", "P" }, 2, "null", 150, dynamite(3)),
    lockon1 = dim.standard({ "C", "D", "H", "I", "L" }, 0, "null", 10, lockon(1)),
    lockon2 = dim.standard({ "B", "E", "G", "H", "M" }, 1, "null", 15, lockon(2)),
    lockon3 = dim.standard({ "A", "D", "K", "N", "O" }, 2, "null", 20, lockon(3)),
    snakegg1 = dim.standard({ "B", "E", "G", "M", "N" }, 0, "wood", 130, snake(1)),
    snakegg2 = dim.standard({ "C", "E", "H", "N", "P" }, 1, "elec", 140, snake(2)),
    snakegg3 = dim.standard({ "A", "C", "F", "L", "S" }, 2, "fire", 150, snake(3)),
    cloud = dim.standard({ "B", "G", "H", "O", "R" }, 0, "aqua", 30, cloud("cloud1", 1)),
    cloudier = dim.standard({ "A", "D", "I", "M", "P" }, 1, "aqua", 50, cloud("cloud2", 2)),
    cloudest = dim.standard({ "C", "F", "J", "K", "O" }, 2, "aqua", 100, cloud("cloud3", 3)),
    drain1 = dim.standard({ "A", "B", "D", "K", "O" }, 1, "null", 50, drain),
    drain2 = dim.standard({ "A", "C", "H", "N", "T" }, 1, "null", 70, drain),
    drain3 = dim.standard({ "A", "E", "F", "L", "Q" }, 2, "null", 90, drain),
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
