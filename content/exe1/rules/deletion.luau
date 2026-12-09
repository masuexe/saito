--!strict
-- EXE1 deletion reaction action (`roles.actions.deletion`).

local deletion = {}

local EXPLOSION = asset.sprite("deletion")
local DELETED_SOUND = asset.sound("deleted")

type State = { timer: number }

deletion.effect = new.effect {
    id = "deletion-effect",
    sprite = EXPLOSION,
    anim = 0,
    palette = 0,
    steps = 20,
}

deletion.action = new.action {
    id = "deletion",
    state = { timer = "u16" },
    update = function(me: Object, s: State)
        if me.step == 0 then
            me:set_status("using_action", false)
            me.visible = true
            battle.play_sound(DELETED_SOUND)
            battle.effect(me.pos, deletion.effect, me.alliance)
            s.timer = 90
            me.step = 4
            return
        end
        s.timer -= 1
        me.visible = (s.timer % 4) < 2
        if s.timer == 0 then
            me:finish_deletion()
        end
    end,
}

return deletion
