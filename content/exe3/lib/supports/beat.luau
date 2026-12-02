--!strict
-- EXE3 Beat NaviCust support actor (A6BE Pool 1 0x20 = 0x080BF14C, sprite 0c-28).

local BEAT_SPRITE = asset.sprite("beat") -- 0c-28
local SWOOP_SOUND = asset.sound("claw") -- 0xBD
local SNATCH_SOUND = asset.sound("momogra-claw") -- 0x10B

local START_DX = 0xF0
local START_DZ = 0x70_0000
local SPEED_X = 0xC_0000
local SPEED_Z = 0x4_0000
local BOUNCE_BRAKE = 0x4_0000
-- Exact A6BE `0c-28` anim 2 length = 8 steps (EXE4-6 uses 10).
local SNATCH_STEPS = 8

local function direction(side: number): number
    return 1 - 2 * side
end

local function glide(me: Object)
    local p, v = me.pos, me.vel
    me.pos = Vec3.new(int.i32(p.x + v.x), int.i32(p.y + v.y), int.i32(p.z + v.z))
end

local function place(me: Object): boolean
    local other = bit32.bxor(me.alliance, 1)
    local target = battle.player(other)
    if not target then
        return false
    end
    local p = target.pos
    me.pos = Vec3.new(int.i32(p.x + direction(other) * START_DX * 0x10000), p.y, int.i32(p.z + START_DZ))
    me.vel = Vec3.new(direction(me.alliance) * SPEED_X, 0, -SPEED_Z)
    return true
end

local function tick(me: Object)
    local p = me.phase
    if p == 0 then
        me.timer = 0x14
        battle.play_sound(SWOOP_SOUND)
        me.phase, me.phase_init = 4, 0
    elseif p == 4 then
        glide(me)
        me.timer -= 1
        if me.timer ~= 0 then
            return
        end
        me.anim = 1
        me.timer = 6
        local v = me.vel
        me.vel = Vec3.new(v.x, v.y, int.i32(-v.z))
        me.phase, me.phase_init = 8, 0
    elseif p == 8 then
        glide(me)
        local v = me.vel
        me.vel = Vec3.new(int.i32(v.x - direction(me.alliance) * BOUNCE_BRAKE), v.y, v.z)
        me.timer -= 1
        if me.timer ~= 0 then
            return
        end
        me.anim = 2
        local target = battle.player(bit32.bxor(me.alliance, 1))
        if target then
            battle.advance_hand(target.alliance)
        end
        battle.play_sound(SNATCH_SOUND)
        me.phase, me.phase_init = 0xC, 0
    elseif p == 0xC then
        if me.sprite.steps < SNATCH_STEPS then
            return
        end
        me.timer = 0x4B
        me.anim = 3
        me.phase, me.phase_init = 0x10, 0
    elseif p == 0x10 then
        me.timer -= 1
        if me.timer ~= 0 then
            return
        end
        me.timer = 0x28
        me.anim = 4
        me.vel = Vec3.new(direction(me.alliance) * SPEED_X, me.vel.y, SPEED_Z)
        me.phase, me.phase_init = 0x14, 0
    elseif p == 0x14 then
        glide(me)
        me.timer -= 1
        if me.timer ~= 0 then
            return
        end
        me:set_lifecycle("destroy")
    else
        error(string.format("EXE3 Beat phase %#x out of range", p))
    end
end

local function init(me: Object)
    local sprite = me.sprite
    sprite:load(BEAT_SPRITE)
    sprite.shadow = "ground"
    me.anim, me.anim_loaded = 0, 0
    sprite:set_animation(0)
    sprite:set_flip(bit32.bxor(me.alliance, me.flip))
    me.visible = true
    if not place(me) then
        me:set_lifecycle("destroy")
        return
    end
    me:set_lifecycle("update")
    tick(me)
end

local kind = new.kind {
    id = "beat",
    pool = "actor",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            init(me)
        elseif l == "update" then
            tick(me)
        else
            local controller = me.related1 :: Object
            local c = controller.state :: { out: boolean }
            c.out = false
            me:free()
        end
        me:update_sprite()
    end,
}

local function spawn(controller: Object, _eaten: Chip?): Object?
    local o = battle.spawn(kind, Vec3.zero)
    if not o then
        return nil
    end
    o.alliance = controller.alliance
    o.related1 = controller
    local c = controller.state :: { out: boolean }
    c.out = true
    o.run_while_dimmed = true
    return o
end

return { kind = kind, spawn = spawn, warps = false } :: SupportActor
