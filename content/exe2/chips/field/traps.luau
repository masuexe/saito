--!strict

local collision = require("../../rules/collision")
local dimming_chips = require("@exelib/dimming")
local hitbox = require("../../lib/hitbox")
local land_mine = require("@exelib/mine/land_mine")
local looks = require("@exelib/looks")
local poltrgst = require("../../lib/poltrgst")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")
local panels = require("@exelib/panels")
local TIMEBOMB_SPRITE = asset.sprite("timebomb") -- `"10-05"`
local MINE_SPRITE = asset.sprite("mine") -- `"0c-1f"`
local EXPLOSION_SPRITE = asset.sprite("explosion") -- `"14-00"` (`Atk7F` anim 1)
local BLAST_FX = new.effect { sprite = EXPLOSION_SPRITE, anim = 0, palette = 0, steps = 29 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local MINE_BLAST_FX = new.effect { sprite = asset.sprite("mine-blast"), anim = 0, palette = 0, steps = 22 }
local BLAST_SOUND = asset.sound("hit-bomb") -- SFX `0x76`
local BIG_BLAST_SOUND = asset.sound("big-explosion") -- SFX `0xED`
local FIZZLE_SHOT_SOUND = asset.sound("charge-shot") -- SFX `0x7F`
local TICK_SOUND = asset.sound("timebomb-tick") -- SFX `0x8A`
local LAST_TICK_SOUND = asset.sound("timebomb-last") -- SFX `0x8B`
local MINE_ARM_SOUND = asset.sound("mine-arm") -- SFX `0xB1`

-- =============================================================================
-- 3. TimeBom1..3 (Chips 88..90, `Dim06` `0x080C3874` -> `0x08008B8C` -> `Atk29` `0x080AA770`):
--    Class-1 (`1`/side summon, `0x080861BE`) `40/60/80`-HP (`0x080C3990`) `"10-05"` `pal 0/1/2` obstacle
--    spawned on frontmost enemy column with free panels; `210`f real-time countdown (`3×60f + 30f`),
--    blasts all panels of whichever side owns `(bx, by)`!
-- =============================================================================
local function frontmost_enemy_free_panel(side: number): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local start_x, end_x, step_x = if side == 0 then 1 else 6, if side == 0 then 6 else 1, if side == 0 then 1 else -1
    local x = start_x
    while (step_x > 0 and x <= end_x) or (step_x < 0 and x >= end_x) do
        local rows: { number } = {}
        for y = 1, 3 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and field.check(x, y, panels.SOLID, panels.OCCUPIED) then
                table.insert(rows, y)
            end
        end
        if #rows > 0 then
            local ry = rows[(battle.rng_positive() % #rows) + 1]
            return x, ry
        end
        x += step_x
    end
    return nil, nil
end

type TimeBomState = { sub: number, ticks: number, init_hp: number, tier: number }

local TIMEBOM_OBJ = new.kind {
    id = "field/timebomb",
    pool = "attack",
    state = poltrgst.mixin({ sub = "u8", ticks = "u16", init_hp = "u16", tier = "u8" }),
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: TimeBomState
            me.visible = true
            local sp = me.sprite
            sp:load(TIMEBOMB_SPRITE)
            -- AE2E `Atk29` (`0x080AA790`): TimeBom1..3 all use `"10-05"` pal `0` (`10-05` only has 2 palettes)
            -- and `SpriteNoMirrorFlip` (`0x080AA7C2`) so countdown digits never mirror on Console 1!
            sp.palette = 0
            sp.shadow = "ground"
            sp:set_flip(0)
            looks.by_console(sp, "hflip", false, true)
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            local hp = if s.init_hp > 0 then s.init_hp else 40
            me.hp, me.max_hp = hp, hp
            me.timer = 6000
            s.sub = 0
            s.ticks = 60
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision.self_damage = 0
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(TICK_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local s = me.state :: TimeBomState
            if poltrgst.step(me, s, true, function(obj)
                if obj.has_collision then
                    obj.collision:set_region(nil)
                end
                obstacle.unregister(obj)
                battle.effect(obj.pos, BLAST_FX)
                battle.play_sound(BLAST_SOUND)
                obj.visible = false
                obj:set_lifecycle("destroy")
            end) then
                return
            end
            local c = me.collision
            c:remove()
            me.sprite.white = false
            if me:take_damage(0) < 0 then
                me.hp = 0
            end
            me:hit_spark()
            if battle.over() or me.hp <= 0 or not field.solid(me.panel_x, me.panel_y) then
                poltrgst.cleanup(s)
                c:set_region(nil)
                obstacle.unregister(me)
                battle.effect(me.pos, PUFF_FX)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            s.ticks -= 1
            if s.ticks == 0 then
                if s.sub < 2 then
                    s.sub += 1
                    s.ticks = 60
                    me.anim, me.anim_loaded = 1 + s.sub, 0xFF
                    battle.play_sound(TICK_SOUND)
                elseif s.sub == 2 then
                    s.sub = 3
                    s.ticks = 30
                    me.anim, me.anim_loaded = 4, 0xFF
                    battle.play_sound(LAST_TICK_SOUND)
                else
                    local cur_p = field.panel(me.panel_x, me.panel_y)
                    local target_side = if cur_p then cur_p.alliance else bit32.bxor(me.alliance, 1)
                    local atk_side = bit32.bxor(target_side, 1)
                    me.alliance = atk_side
                    local area = regions.other_area[atk_side]
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0, -- Null (`AE2E` `0x080AA968`)!
                        z = 0,
                        region = area,
                        hit_effect = sparks.blast,
                        target = collision.hits_both_sides,
                        self_type = collision.piercing,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.region_effects(me.panel_x, me.panel_y, area, atk_side, BLAST_FX, 0)
                    battle.play_sound(BIG_BLAST_SOUND)
                    battle.shake_camera(1, 30)
                    c:set_region(nil)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type TimeBomCtrlState = { bonus: number, hp: number, tier: number }

local TIMEBOM_CTRL = new.kind {
    id = "field/timebomb-controller",
    pool = "effect",
    state = { bonus = "u16", hp = "u16", tier = "u8" },
    update = dimming_chips.phases {
        name = "TimeBomb",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local s = me.state :: TimeBomCtrlState
                local rx, ry = frontmost_enemy_free_panel(me.alliance)
                if rx and ry and field.valid(rx, ry) and field.check(rx, ry, panels.SOLID, panels.OCCUPIED) then
                    local o = battle.spawn(TIMEBOM_OBJ)
                    if o then
                        o.panel_x, o.panel_y = rx, ry
                        o.alliance, o.flip = me.alliance, me.flip
                        o.hp, o.max_hp = s.hp, s.hp
                        local ts = o.state :: TimeBomState
                        ts.init_hp = s.hp
                        ts.tier = s.tier
                        o:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                        o.run_while_dimmed = true
                        obstacle.register(o, me.alliance, 1)
                    end
                else
                    battle.play_sound(FIZZLE_SHOT_SOUND)
                end
                me.timer = 20
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

-- =============================================================================
-- 4. Mine (Chip 94, `Dim29` `0x080C6318` -> `Atk78` `0x080B58C4`):
--    Class-0 `1`-HP `"0c-1f"` trap on random unoccupied solid enemy panel (also evicts Class-1 at `0x080C63CC`):
--    - Runs a `120`f (`60` hops × `2`f, `SFX 0xB1` each hop) panel-roulette animation across all valid
--      unoccupied enemy panels while dimmed (`run_while_dimmed = true`), then locks onto the chosen
--      panel with active `collision.mine` (`0x0004_0000` flag preventing a second Mine from stacking on
--      the same panel!), turns invisible (`visible = false`, `run_while_dimmed = false`), and holds `60`f
--      (`Dim29` `0x080C63EA..0x080C641E`) before battle resumes!
--    - Detonates for `300` Null (`SFX 0x76`, `14-16` blast) on contact via collision.
-- =============================================================================
local MINE_OBJ = land_mine.make_kind {
    id = "field/mine-trap",
    sprite = MINE_SPRITE,
    hop_sound = MINE_ARM_SOUND,
    blast = MINE_BLAST_FX,
    blast_sound = BLAST_SOUND,
    self_type = collision.mine,
    target = collision.hits_both_sides,
    forbid_mask = 0x3F8C_0080, -- `panels.OCCUPIED` + `0x0004_0000` (existing armed Mine!)
    clear_dimmed_on_arm = true,
}

local MINE_CTRL = new.kind {
    id = "field/mine-controller",
    pool = "effect",
    state = { bonus = "u16" },
    update = dimming_chips.phases {
        name = "Mine",
        hidden = false,
        effect = function(me: Object)
            if me.phase_init == 0 then
                local s = me.state :: { bonus: number }
                local o = land_mine.spawn(MINE_OBJ, me.alliance, dimming_chips.damage_plus(me, s.bonus))
                if o then
                    -- AE2E `Dim29` (`0x080C63CC`): evict Class-1 slot before keeping Class-0 registration.
                    obstacle.unregister(o)
                    obstacle.register(o, me.alliance, 1)
                    obstacle.unregister(o)
                    obstacle.register(o, me.alliance, 0)
                    me.related2 = o
                end
                me.timer = 60
                me.phase_init = 4
            end
            -- AE2E `Dim29` (`0x080C6400..0x080C6404`): hold dimming while Mine is still in roulette (`run_while_dimmed`)!
            local mine = me.related2
            if mine and mine.active and mine.run_while_dimmed then
                return
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}


local function timebom_hook(hp: number, tier: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(TIMEBOM_CTRL, user, spec, true)
        if o then
            local s = o.state :: TimeBomCtrlState
            s.bonus = spec.bonus
            s.hp = hp
            s.tier = tier
        end
        return o
    end
end

local timebom1: Chip = {
    codes = { "C", "G", "K", "M", "Z", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 0,
    mb = 32,
    damage = 70,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = timebom_hook(40, 1),
}
local timebom2: Chip = {
    codes = { "F", "G", "K", "O", "Z", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 1,
    mb = 48,
    damage = 120,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = timebom_hook(60, 2),
}
local timebom3: Chip = {
    codes = { "E", "G", "K", "P", "Z", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 2,
    mb = 64,
    damage = 200,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = timebom_hook(80, 3),
}
local mine: Chip = {
    codes = { "L", "N", "R", "S", "V", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 3,
    mb = 12,
    damage = 300,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(MINE_CTRL, user, spec, true)
        if o then
            (o.state :: { bonus: number }).bonus = spec.bonus
        end
        return o
    end,
}

return {
    timebom1 = timebom1,
    timebom2 = timebom2,
    timebom3 = timebom3,
    mine = mine,
}
