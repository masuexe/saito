--!strict
-- Atk0C and Atk16 both search a row one panel per tick. On contact the
-- bullet presents one damaging region and draws one effect per valid panel.
local bullet = require("@exelib/bullet")
local collision = require("../rules/collision")

return bullet.make_kind("spread-shot", {
    probe = collision.nothing,
    attack = collision.attack,
    target = collision.ally_and_obstacle,
})
