--!strict
-- EXE3 Poison chips (ROM-verified against A6BE `bn3.gba`):
--   - PoisMask (0x06C) & PoisFace (0x06D): Family 44 (0x080B398A) -> AtkObj 0x34 (0x080DC320).
--     A-held channeling mask obstacle (`10-10` pal 0/1, 56t..1200t) emitting poison clouds
--     (SFX `0xF5`) that drain enemy HP every 5t.
--   - Anubis (0x0CC): Dimming 33 (0x080FAB04) -> AtkObj 0x4C (0x080DF75C).
--     Drops 300 HP destructible statue (`0c-29` anim 1 pal 1, 6000t life, SFX `0x7E` + 30t shake)
--     draining 1 HP/tick from opponent (`collision.drain`) + rising bubbles every 16t.

local anims = require("../lib/anims")
local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local regions = require("@exelib/regions")
local statue = require("@self/statue")

local POISMASK_SPRITE = asset.sprite("poismask")
local SMALL_PUFF_SPRITE = asset.sprite("small-puff")

local POISON_FX = new.effect { sprite = SMALL_PUFF_SPRITE, anim = 1, palette = 0, steps = 14 }
local POISON_CLOUD_SOUND = asset.sound("poison-cloud")

local DRAIN_ELEMENT, DRAIN_DAMAGE, DRAIN_COUNTER = 5, 1, 0x81

-- =============================================================================
-- 1. PoisMask (0x06C) & PoisFace (0x06D): A-held channeling mask (56t..1200t)
-- =============================================================================
type MaskObjState = {
    wide: boolean,
    owner: Object?,
    alive: boolean,
}

local POISMASK_OBJ = new.kind {
    id = "poison/mask-visual",
    pool = "attack",
    state = { wide = "bool", owner = "object", alive = "bool" },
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
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            s.alive = true
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local s = me.state :: MaskObjState
            local owner = s.owner
            if battle.over() or not s.alive or not owner or not owner.active or owner:status("dead") then
                me:set_lifecycle("destroy")
                return
            end
            me.panel_x, me.panel_y = owner.panel_x, owner.panel_y
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type MaskActState = {
    timer: number,
    mask: Object?,
}

local function release_mask(s: MaskActState)
    local m = s.mask
    if m and m.active then
        (m.state :: MaskObjState).alive = false
    end
    s.mask = nil
end

local function make_poison_action(id: string, wide: boolean): Action
    return new.action {
        id = id,
        state = { timer = "u16", mask = "object" },
        update = function(me: Object, s: MaskActState)
            if me.step_init == 0 then
                me:set_animation(anims.FLAMETHROWER)
                me:set_status("using_action", true)
                s.timer = 0
                local m = battle.spawn(POISMASK_OBJ)
                if m then
                    m.panel_x, m.panel_y = me.panel_x, me.panel_y
                    m.alliance, m.flip = me.alliance, me.flip
                    local ms = m.state :: MaskObjState
                    ms.wide = wide
                    ms.owner = me
                    s.mask = m
                end
                battle.play_sound(POISON_CLOUD_SOUND)
                me.step_init = 4
            end
            local t = s.timer
            local tx = me.panel_x + me.facing
            local region = if wide then regions.other_area[me.alliance] else regions.wide_long
            if t % 5 == 0 and field.valid(tx, me.panel_y) then
                battle.hitbox(me, {
                    panel_x = if wide then me.panel_x else tx,
                    panel_y = me.panel_y,
                    element = DRAIN_ELEMENT,
                    z = 0x10_0000,
                    region = region,
                    hit_effect = nil,
                    target = collision.nothing,
                    self_type = collision.drain,
                    damage = DRAIN_DAMAGE,
                    stamina = DRAIN_COUNTER,
                    hit_mod = 0,
                })
            end
            if t % 20 == 0 then
                battle.play_sound(POISON_CLOUD_SOUND)
                if field.valid(tx, me.panel_y) then
                    battle.region_effects(if wide then me.panel_x else tx, me.panel_y, region, me.alliance, POISON_FX, 0x10_0000)
                end
            end
            s.timer = t + 1
            if s.timer >= 1200 or (s.timer >= 56 and not me:held("a")) then
                release_mask(s)
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 2. Anubis (0x0CC): 300 HP destructible statue (0c-29 anim 1 pal 1, 6000t life)
-- =============================================================================
local ANUBIS_CTRL = new.kind {
    id = "poison/anubis-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "Anubis",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local user = me.related1
                if user then
                    local tx = user.panel_x + user.facing
                    local ty = user.panel_y
                    if field.valid(tx, ty) then
                        statue.spawn(user, tx, ty, 300, 1, 1)
                    end
                end
                me.timer = 24
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t < 0 then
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
    flags = { "has_damage", "standard_library", "library" },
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
    flags = { "has_damage", "standard_library", "library" },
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
