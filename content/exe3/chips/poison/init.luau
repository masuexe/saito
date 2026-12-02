--!strict
-- EXE3 Poison chips (ROM-verified against A6BE `bn3.gba`):
--   - PoisMask (0x06C) & PoisFace (0x06D): Family 44 (0x080B398A) -> AtkObj 0x34 (0x080DC320).
--     MegaMan holds Style idle pose while 1-HP destructible mask (`10-10` pal 0/1, `z = 0`)
--     plays 53t intro (`anim 1`) on owner's panel, steps 1 panel ahead into `anim 2` (playing
--     SFX `0xF5` once), spawns 1 rising purple poison cloud (`14-02` pal 1) every 16t, and
--     drains 1 HP every 5t across `regions.row` (PoisMask) / `regions.wide_long` (PoisFace).
--   - Anubis (0x0CC): Dimming 33 (0x080FAB04) -> AtkObj 0x4C (0x080DF75C).
--     Drops 300 HP destructible statue (`0c-29` anim 1 pal 1, 6000t life, SFX `0x7E` + 30t shake)
--     draining 1 HP/tick from opponent (`collision.drain`) + rising bubbles every 16t.

local anims = require("../lib/anims")
local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local regions = require("@exelib/regions")
local rising_bubble = require("../objects/rising_bubble")
local statue = require("@self/statue")

local POISMASK_SPRITE = asset.sprite("poismask")
local POISON_CLOUD_SOUND = asset.sound("poison-cloud")

local DRAIN_ELEMENT, DRAIN_DAMAGE, DRAIN_COUNTER = 5, 1, 0x81
local BODY_OR_OBJ_HIT = 0x3F800000

-- =============================================================================
-- 1. PoisMask (0x06C) & PoisFace (0x06D): A-held channeling mask (56t + 1200t)
-- =============================================================================
type MaskObjState = {
    wide: boolean,
    destroyed: boolean,
    cloud_seq: number,
}

local function spawn_poison_cloud(me: Object, s: MaskObjState)
    -- ROM 0x080DC518: collect valid in-bounds panels of region 0x08 (`row`) or 0x11 (`wide_long`),
    -- stepping both dx and dy by `me.facing` (`0x080DC53C..0x080DC546`), then round-robin (`cloud_seq % n`)
    -- spawn ONE purple rising poison puff (`14-02` anim 1, palette 1, z = 0).
    local reg = if s.wide then regions.wide_long else regions.row
    local ax = int.i8(me.panel_x)
    local ay = int.i8(me.panel_y)
    local dir = me.facing
    local valid_panels: { number } = {}
    for _, off in reg.panels or {} do
        local px = ax + off[1] * dir
        local py = ay + off[2] * dir
        if px >= 1 and px <= 6 and py >= 1 and py <= 3 and field.valid(px, py) then
            table.insert(valid_panels, bit32.bor(px, bit32.lshift(py, 4)))
        end
    end
    local count = #valid_panels
    if count == 0 then
        return
    end
    local pick = valid_panels[(s.cloud_seq % count) + 1]
    s.cloud_seq = int.u16(s.cloud_seq + 1)
    local cx, cy = field.center(bit32.band(pick, 7), bit32.rshift(pick, 4))
    rising_bubble.spawn(Vec3.new(cx, cy, 0), 1)
end

local POISMASK_OBJ = new.kind {
    id = "poison/mask-visual",
    pool = "attack",
    state = { wide = "bool", destroyed = "bool", cloud_seq = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: MaskObjState
            me.visible = true
            local sprite = me.sprite
            sprite:load(POISMASK_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = if s.wide then 1 else 0
            -- ROM 0x080DC372: `10-10` raw art faces LEFT; `alliance ^ 1` flips Side 0 right and Side 1 left.
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.element = 0
            me.hp, me.max_hp = 1, 1
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM 0x080DC3A6 / 0x080DC3B4: ColRow 0x32 (`own_object + breaking`) vs 0x36 (`hit_by_other_side`), hit_mod = 5, Guard (`0x04`).
            me:setup_collision(collision.poison_mask, collision.hit_by_other_side, 5)
            me:set_status("guard", true)
            me.collision:set_region(nil)
            me.collision:present()
            s.destroyed = false
            s.cloud_seq = 0
            -- ROM 0x080DC3CA -> 0x080DC424: starts Stage 0 (`anim = 1`, 53 ticks) on tick 0.
            me.anim, me.anim_loaded = 1, 0xFF
            me.phase = 4
            me:set_lifecycle("update")
            me.phase = 4
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            -- ROM 0x080DC4E6: 1-HP hurtbox (instant break on body/object touch or >= 1 damage).
            if bit32.btest(c.hit_flags, BODY_OR_OBJ_HIT) or me:take_damage(0) < 0 then
                me.hp = 0
            end
            local s = me.state :: MaskObjState
            local owner = me.related1
            local interrupted = not owner or not owner.active or owner:status("dead") or not owner:status("using_action")
            if battle.over() or me.hp == 0 or s.destroyed or interrupted then
                if interrupted then
                    s.destroyed = true
                end
                me.visible = false
                c:set_region(nil)
                c:present()
                me:set_lifecycle("destroy")
                return
            end
            if not battle.dimmed() then
                if me.phase == 4 then
                    -- ROM 0x080DC434: wait for 53-tick `anim 1` intro to finish, then step 1 panel ahead!
                    if me.sprite.steps >= 53 then
                        me.anim, me.anim_loaded = 2, 0xFF
                        local nx = int.u8(me.panel_x + me.facing)
                        me.panel_x = nx
                        c.panel_x, c.panel_y = nx, me.panel_y
                        me:set_coordinates_from_panel()
                        me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                        battle.play_sound(POISON_CLOUD_SOUND)
                        c:set_region(regions.single)
                        me.timer = 16
                        -- ROM 0x080DC468 reads 0x080DC31C[wide] -> first drain tick is 8t for PoisFace, 5t for PoisMask.
                        me.timer2 = if s.wide then 8 else 5
                        me.phase = 8
                    end
                elseif me.phase == 8 then
                    -- ROM 0x080DC480: 1 purple poison cloud every 16t, 1-HP drain hitbox every 5t.
                    local ct = me.timer - 1
                    if ct <= 0 then
                        me.timer = 16
                        spawn_poison_cloud(me, s)
                    else
                        me.timer = ct
                    end
                    local dt = me.timer2 - 1
                    if dt <= 0 then
                        me.timer2 = 5
                        battle.hitbox(me, {
                            panel_x = me.panel_x,
                            panel_y = me.panel_y,
                            element = DRAIN_ELEMENT,
                            z = me.pos.z,
                            region = if s.wide then regions.wide_long else regions.row,
                            hit_effect = nil,
                            target = collision.nothing,
                            self_type = collision.drain,
                            damage = DRAIN_DAMAGE,
                            stamina = DRAIN_COUNTER,
                            hit_mod = 0,
                        })
                    else
                        me.timer2 = dt
                    end
                end
            end
            c:present()
            me:update_sprite()
        else
            -- ROM 0x080DC4C8: if broken (`not s.destroyed`), clear `owner.related1` so MegaMan exits attack!
            local s = me.state :: MaskObjState
            if not s.destroyed then
                local owner = me.related1
                if owner and owner.related1 == me then
                    owner.related1 = nil
                end
            end
            me:destroy()
        end
    end,
}

type MaskActState = {
    startup: number,
    channel: number,
}

local function make_poison_action(id: string, wide: boolean): Action
    return new.action {
        id = id,
        state = { startup = "i16", channel = "u16" },
        update = function(me: Object, s: MaskActState)
            local step = me.step
            if step == 0 then
                -- ROM 0x080B39B0: open counter window, hold Style idle pose (`0x080B57D2`), spawn mask at owner panel.
                me:open_counter_window()
                me:set_animation(anims.idle(me))
                me:set_status("using_action", true)
                local m = battle.spawn(POISMASK_OBJ)
                if m then
                    m.panel_x, m.panel_y = me.panel_x, me.panel_y
                    m.alliance, m.flip = me.alliance, 0
                    m:set_damage_word(100)
                    m.related1 = me
                    ;(m.state :: MaskObjState).wide = wide
                    me.related1 = m
                end
                s.startup = 56
                s.channel = 1200
                me.step, me.step_init = 4, 0
            elseif step == 4 then
                -- ROM 0x080B39DA: 56 unconditional startup ticks, then up to 1200 ticks while A is held and mask lives.
                local st = s.startup - 1
                if st >= 0 then
                    s.startup = st
                    return
                end
                s.startup = -1
                local ch = s.channel - 1
                s.channel = ch
                local m = me.related1
                if ch == 0 or m == nil or not m.active or not me:held("a") then
                    if m and m.active then
                        (m.state :: MaskObjState).destroyed = true
                    end
                    me.related1 = nil
                    me.step, me.step_init = 8, 0
                end
            else
                -- ROM 0x080B3A08: exit attack on step 8.
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 2. Anubis (0x0CC): 50 HP destructible statue (0c-29 anim 0 pal 0, 6000t life, 6t drain)
--    ROM Dimming 33 (A6BE 0x080FAB04): 2t delay (`0x080FAB98`) -> spawn AtkObj 0x4C -> 90t wait (`0x080FABEE`).
-- =============================================================================
local ANUBIS_CTRL = new.kind {
    id = "poison/anubis-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "Anubis",
        effect = function(me: Object)
            if me.phase_init == 0 then
                me.timer = 2
                me.phase_init = 4
                return
            elseif me.phase_init == 4 then
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t > 0 then
                    return
                end
                local user = me.related1
                if user then
                    local tx = user.panel_x + user.facing
                    local ty = user.panel_y
                    if field.valid(tx, ty) then
                        statue.spawn(user, tx, ty, 50, 6, 0, 0)
                    end
                end
                me.timer = 90
                me.phase_init = 8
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

local poismask: Chip = {
    action = make_poison_action("poismask/action", false),
    codes = { "A", "F", "N", "Q", "V", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 30,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local poisface: Chip = {
    action = make_poison_action("poisface/action", true),
    codes = { "A", "N", "Q", "V", "W", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 38,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local anubis: Chip = {
    codes = { "A" },
    element = "null",
    family = "summon",
    class = "mega",
    rarity = 4,
    mb = 90,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        return dimming_chips.spawn(ANUBIS_CTRL, user, spec)
    end,
}

return {
    poismask = poismask,
    poisface = poisface,
    anubis = anubis,
}
