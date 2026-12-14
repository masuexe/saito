--!strict
-- refreshes one timer, so a completed step only ever costs 10 HP.
local api = require("../rules/api")
local AURA = asset.sprite("drain")
local HIT = asset.sound("damage")

local aura = new.kind {
    id = "drain",
    pool = "effect",
    state = { moved = "bool" },
    update = function(me: Object)
        local target = me.related1
        local state = api.state(me.alliance)
        if battle.over() or not target or not target.active or target.hp == 0 or state.drain_ticks == 0 then
            state.drain_ticks = 0
            if state.drain_aura == me then
                state.drain_aura = nil
            end
            me:free()
            return
        end
        if me.lifecycle == "init" then
            me.sprite:load(AURA)
            me.sprite:set_flip(me.alliance)
            me.sprite:set_animation(0)
            me:set_lifecycle("update")
        end
        me.pos = target.pos
        me.visible = target.visible
        me.sprite:step()
        local s = me.state :: { moved: boolean }
        local moved = target:status("move_complete")
        if moved and not s.moved then
            -- B6XJ OV0 0x0206EB70: step-drain adds 10 direct damage and routes through
            -- Act00_DamageNormal (flinch unless IronBody/MAX MODE + damage SFX + 78f mercy).
            target:subtract_hp(10)
            target.sprite.white = true
            battle.play_sound(HIT)
            if target.hp > 0 then
                if not battle.max_mode() and not target:status("iron_body") then
                    target:set_request("flinch", true)
                end
                target:set_request("mercy_flash", true)
            end
        end
        s.moved = moved
        state.drain_ticks = (state.drain_ticks :: number) - 1
        if state.drain_ticks == 0 then
            if state.drain_aura == me then
                state.drain_aura = nil
            end
            me:free()
        end
    end,
}

-- ColAttr 48 on Snakegg2 carries the same 0x00800000 flag as Thunder.
return function(shot: Object)
    local target = battle.player(1 - shot.alliance)
    if not target or not target.active or not bit32.btest(shot.collision.hit_flags, 0x0C00_0000)
        or target.collision.barrier_hp ~= 0 then
        return
    end
    local state = api.state(target.alliance)
    if state.drain_ticks == 0 then
        local o = battle.spawn(aura, target.pos)
        if not o then
            return
        end
        o.alliance = target.alliance
        o.related1 = target
        state.drain_aura = o
    end
    state.drain_ticks = 600
end
