--!strict
-- EXE3 MetaGel1 (0x085), MetaGel2 (0x086), MetaGel3 (0x087) (ROM Dimming 22 A6BE 0x080F9F78 -> AtkObj 0x3D 0x080DD580):
--   - Shuffles rows `{1, 2, 3}`, waits 12t, spawns 3 gels 12t apart on the front-most enemy column (`0x0800BA80`),
--     then waits 120 ticks (`0x78` at `0x080FA040`) before undimming!
--   - Gel (`04-1c` `metagel-obj`, `shadow = "with_sprite"`, `palette = 0/1/2`, `flip = alliance ^ 1`):
--     starts at `z = 256px` in `anim = 2` (24t loop) with SFX `0xDA` (`metagel-fall`), falls `-8 px/t` ->
--     lands at `z = 0` with SFX `0xAC` (`bubble`) + Aqua `collision.thrown` hitbox (`hit_mod = 3`, `sparks.aqua`);
--     if solid unoccupied enemy panel, steals panel (`0x0800B7C4`, no back-column spare in BN3!), plays `anim = 3`
--     (12t splash) -> sits in `anim = 0` for 60t -> vanishes with `14-09` anim 0 (4t flash) at `z + 16px`!

local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local panels = require("@exelib/panels")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local GEL_SPRITE = asset.sprite("metagel-obj") -- A6BE 04-1c
local VANISH_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 4 } -- A6BE 14-09 anim 0
local DROP_SOUND = asset.sound("metagel-fall") -- A6BE 0xDA
local LAND_SOUND = asset.sound("bubble") -- A6BE 0xAC

local START_Z, DROP_SPEED = 0x100_0000, 0x8_0000
local STOLEN_TICKS = 0x708
local STAY_TICKS = 60
local FALL_STEPS, SPLASH_STEPS = 24, 12
local GEL_INTERVAL = 12
local POST_WAIT = 120

local function stays(x: number, y: number, side: number): boolean
    if side == 0 then
        return field.check(x, y, 0x30, panels.OCCUPIED)
    end
    return field.check(x, y, 0x10, 0x3F88_00A0)
end

local function may_take(x: number, y: number, side: number): boolean
    local pnl = field.panel(x, y)
    if not pnl or pnl.kind == "missing" then
        return false
    end
    if side == 0 then
        return field.check(x, y, 0x20, panels.OCCUPIED)
    end
    return field.check(x, y, 0x00, 0x3F88_00A0)
end

type GelState = { palette: number }

local function flash_out(me: Object)
    local p = me.pos
    battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), VANISH_FX)
end

local function tick_gel(me: Object)
    if battle.over() then
        me.lifecycle = "destroy"
        return
    end
    local a = me.action
    if a == 0 then
        local p = me.pos
        local z = int.i32(p.z - me.vel.z)
        me.pos = Vec3.new(p.x, p.y, z)
        if z > 0 then
            me:update_sprite()
            return
        end
        me.pos = Vec3.new(p.x, p.y, 0)
        battle.play_sound(LAND_SOUND)
        local x, y = me.panel_x, me.panel_y
        local h = battle.hitbox(me, {
            panel_x = x,
            panel_y = y,
            element = 2, -- Aqua
            z = 0,
            region = regions.single,
            hit_effect = sparks.aqua,
            target = collision.hits_navis,
            self_type = collision.thrown,
            damage = me.damage,
            stamina = me.stamina,
            hit_mod = 3,
        })
        if h then
            h.run_while_dimmed = true
        end
        if not stays(x, y, me.alliance) then
            flash_out(me)
            me:free()
            return
        end
        if may_take(x, y, me.alliance) then
            field.set_alliance(x, y, me.alliance)
            field.set_column_timer(x, STOLEN_TICKS)
        end
        me.action = 4
    elseif a == 4 then
        me.anim = 3
        me.action = 8
    elseif a == 8 then
        local done = if me.sprite.animation == 3
            then me.sprite.steps >= SPLASH_STEPS
            else me.sprite.steps >= FALL_STEPS
        if done then
            me.anim = 0
            me.timer = STAY_TICKS
            me.action = 12
        end
    else
        local t = me.timer - 1
        me.timer = int.u16(t)
        if t <= 0 then
            flash_out(me)
            me.lifecycle = "destroy"
            return
        end
    end
    me:update_sprite()
end

local GEL_KIND = new.kind {
    id = "metagel/gel",
    pool = "attack",
    state = { palette = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sprite = me.sprite
            sprite:load(GEL_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = (me.state :: GelState).palette
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 2, 0xFF
            me.vel = Vec3.new(me.vel.x, me.vel.y, DROP_SPEED)
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, START_Z)
            battle.play_sound(DROP_SOUND)
            me:set_lifecycle("update")
            tick_gel(me)
        elseif l == "update" then
            tick_gel(me)
        else
            me:free()
        end
    end,
}

local function find_front_enemy_column(side: number): number
    local start_x = if side == 0 then 1 else 6
    local step_x = if side == 0 then 1 else -1
    local x = start_x
    for _ = 1, 6 do
        for y = 1, 3 do
            local p = field.panel(x, y)
            if p and p.alliance ~= side then
                return x
            end
        end
        x += step_x
    end
    return 0
end

type CtrlState = {
    bonus: number,
    palette: number,
    left: number,
    order: { number },
}

local CTRL_KIND = new.kind {
    id = "metagel/controller",
    pool = "effect",
    state = { bonus = "u16", palette = "u8", left = "i32", order = "u8[3]" },
    update = dimming_chips.phases {
        name = "MetaGel",
        effect = function(me: Object)
            local s = me.state :: CtrlState
            local phase = me.phase
            if phase == 0 then
                s.left = 3
                local order = { 1, 2, 3 }
                panels.shuffle(order, 3, 4)
                for k = 1, 3 do
                    s.order[k] = order[k]
                end
                me.timer = GEL_INTERVAL
                me.phase, me.phase_init = 4, 0
            elseif phase == 4 then
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t > 0 then
                    return
                end
                s.left -= 1
                if s.left < 0 then
                    me.timer = POST_WAIT
                    me.phase, me.phase_init = 8, 0
                    return
                end
                local y = s.order[s.left + 1]
                local x = find_front_enemy_column(me.alliance)
                if x ~= 0 then
                    local g = battle.spawn(GEL_KIND, Vec3.zero)
                    if g then
                        g.panel_x, g.panel_y = x, y
                        g.alliance = me.alliance
                        g:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                        g.run_while_dimmed = true
                        ;(g.state :: GelState).palette = s.palette
                    end
                end
                me.timer = GEL_INTERVAL
            else
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t <= 0 then
                    dimming_chips.done(me)
                end
            end
        end,
    },
}

local function make_hook(palette: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(CTRL_KIND, user, spec)
        if o then
            local s = o.state :: CtrlState
            s.bonus = spec.bonus
            s.palette = palette
        end
        return o
    end
end

local metagel1: Chip = {
    codes = { "B", "C", "D", "K", "Y", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 0,
    mb = 18,
    damage = 90,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = make_hook(0),
}

local metagel2: Chip = {
    codes = { "E", "F", "G", "P", "S" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 1,
    mb = 28,
    damage = 130,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = make_hook(1),
}

local metagel3: Chip = {
    codes = { "G", "H", "S", "T", "U" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 2,
    mb = 38,
    damage = 170,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = make_hook(2),
}

return {
    metagel1 = metagel1,
    metagel2 = metagel2,
    metagel3 = metagel3,
}
