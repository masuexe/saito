--!strict
-- Eff17 for the stage rocks and both kinds of deployed cube.
local ROCK = asset.sprite("rock")
local ICE = asset.sprite("ice-cube")
local BREAK = asset.sound("rock-break")

local debris = new.kind {
    id = "cube/debris",
    pool = "effect",
    state = { ice = "bool", palette = "u8" },
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(if me.state.ice then ICE else ROCK)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_animation(me.anim)
            me.sprite.palette = me.state.palette
            me.visible = true
            me:set_lifecycle("update")
        end
        local p, v = me.pos, me.vel
        me.pos = Vec3.new(p.x + v.x, p.y, p.z + v.z)
        me.vel = Vec3.new(v.x, 0, v.z - 0x4000)
        if me.pos.z < 0 then
            me:free()
        end
    end,
}

return function(me: Object, ice: boolean?, palette: number?, run_while_paused: boolean?)
    for dir = -1, 1, 2 do
        local piece = battle.spawn(debris, me.pos)
        if piece then
            piece.state.ice = ice == true
            piece.state.palette = palette or 0
            piece.anim = if dir == 1 then 2 else 3
            piece.vel = Vec3.px(dir * 2, 0, 3)
            if run_while_paused then
                piece.run_while_paused = true
            end
        end
    end
    battle.play_sound(BREAK)
    me:destroy()
end
