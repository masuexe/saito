--!strict
-- EXE2 Non-Dimming Support Action Chips: PoisMask (107), PoisFace (108), Catcher (136), Mindbndr (137).

local anims = require("../../lib/anims")
local collision = require("../../rules/collision")
local projectile = require("../../objects/projectile")
local projectile_lib = require("../../lib/projectile")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")
local statuses = require("../../rules/status")

local POISMASK_SPRITE = asset.sprite("poismask")
local CATCHER_UFO_SPRITE = asset.sprite("catcher-ufo") -- AE2E `Atk67`: `"04-24"`
local CATCHER_CHIP_SPRITE = asset.sprite("catcher-chip") -- AE2E `Eff29[1]`: `"10-3c"` `anim 1`

local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 29 }
local POISON_MIST_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 1, steps = 16 }

local HIT_SOUND = asset.sound("hit") -- SFX `0x6F`
local POISON_SOUND = asset.sound("poison-cloud")
local BUSTER_SOUND = asset.sound("buster-shot") -- SFX `0x6E` (`Mindbndr`)
local ZAPRING_SOUND = asset.sound("zapring") -- SFX `0xB0` (`Catcher` launch)
local CATCHER_STEAL_SOUND = asset.sound("catcher-steal") -- SFX `0x123` (`Catcher` steal)

local DRAIN_ELEMENT, DRAIN_DAMAGE, DRAIN_COUNTER = 5, 1, 0x81

-- =============================================================================
-- 1. PoisMask (107) & PoisFace (108): Non-dimming A-held poison drain mask!
--    AE2E `ChipAct26` (`0x0808791E`) + `Atk35` (`0x080AC1A8..0x080AC3D8`):
--    - Spawns `"10-1b"` (`pal = 0/1`, `SpriteNoShadow`) on user's panel playing `anim 1` (`53`f)
--      with collision OFF; on completion shifts 1 panel ahead `(ux + facing, uy)`, switches to
--      `anim 2`, plays `SFX 0xF5`, enables `1`-HP mask collision, sprays rising purple poison mist
--      (`14-01:a1 pal 1`) every `16`f, and drains `1` HP every `10`f over `2x1` (`regions.long`) for
--      `PoisMask` or every `5`f over `2x3` (`regions.wide_long`) for `PoisFace`!
-- =============================================================================
type MaskObjState = { wide: boolean, destroyed: boolean, active_phase: boolean, startup: number, mist_tick: number, mist_idx: number }

local POISMASK_OBJ = new.kind {
    id = "support/poismask-obj",
    pool = "attack",
    state = { wide = "bool", destroyed = "bool", active_phase = "bool", startup = "u8", mist_tick = "u8", mist_idx = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: MaskObjState
            me.visible = true
            local sp = me.sprite
            sp:load(POISMASK_SPRITE)
            sp.shadow = "with_sprite"
            sp.palette = if s.wide then 1 else 0
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.hp, me.max_hp = 1, 1
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.poison_mask, collision.hit_by_other_side, 5)
            me:set_status("guard", true)
            me.collision:set_region(nil)
            s.destroyed = false
            s.active_phase = false
            -- AE2E `Atk35` (`0x080AC270..0x080AC28A`): `anim 1` runs `53`f on user's panel before activating!
            s.startup = 53
            s.mist_tick = 16
            s.mist_idx = 0
            me.anim, me.anim_loaded = 1, 0xFF
            me.timer = if s.wide then 2 else 10
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            me:hit_spark()
            local s = me.state :: MaskObjState
            if s.active_phase then
                local killed = me:take_damage(0) < 0
                if killed or c:element_damage(5) > 0 or bit32.btest(c.hit_flags, 0x3F800002) then
                    me.hp = 0
                end
            end
            local owner = me.related1
            local interrupted = not owner or not owner.active or owner:status("dead") or not owner:status("using_action")
            if battle.over() or me.hp == 0 or s.destroyed or interrupted then
                if not s.destroyed and owner and owner.related1 == me then
                    owner.related1 = nil
                end
                me.visible = false
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if not battle.dimmed() then
                if not s.active_phase then
                    s.startup -= 1
                    if s.startup <= 0 then
                        local dir = if me.alliance == 0 then 1 else -1
                        me.panel_x = me.panel_x + dir
                        me:set_coordinates_from_panel()
                        me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                        c.panel_x, c.panel_y = me.panel_x, me.panel_y
                        if field.valid(me.panel_x, me.panel_y) then
                            c:set_region(regions.single)
                        else
                            c:set_region(nil)
                        end
                        me.anim, me.anim_loaded = 2, 0xFF
                        battle.play_sound(POISON_SOUND)
                        s.active_phase = true
                        s.mist_tick = 16
                        me.timer = if s.wide then 2 else 10
                    end
                    me:update_sprite()
                    return
                end

                local reg = if s.wide then regions.wide_long else regions.long
                s.mist_tick -= 1
                if s.mist_tick <= 0 then
                    s.mist_tick = 16
                    local dir = if me.alliance == 0 then 1 else -1
                    local panels: { { number } } = {}
                    for _, off in reg.panels or {} do
                        local px = me.panel_x + off[1] * dir
                        local py = me.panel_y + off[2]
                        if field.valid(px, py) and field.solid(px, py) then
                            panels[#panels + 1] = { px, py }
                        end
                    end
                    if #panels > 0 then
                        local pick = panels[(s.mist_idx % #panels) + 1]
                        s.mist_idx = (s.mist_idx + 1) % #panels
                        local cx, cy = field.center(pick[1], pick[2])
                        battle.effect(Vec3.new(cx, cy, 0), POISON_MIST_FX, 0, 0)
                    end
                end

                me.timer -= 1
                if me.timer <= 0 then
                    -- AE2E `Atk35` (`0x080AC174` / `0x080AC30C`):
                    -- `PoisMask` = 1 HP / 10f over `region 0x02` (`2x1`); `PoisFace` = 1 HP / 5f over `region 0x10` (`2x3`)!
                    me.timer = if s.wide then 5 else 10
                    if field.valid(me.panel_x, me.panel_y) then
                        battle.hitbox(me, {
                            panel_x = me.panel_x,
                            panel_y = me.panel_y,
                            element = DRAIN_ELEMENT,
                            z = 0,
                            region = reg,
                            hit_effect = nil,
                            target = collision.nothing,
                            self_type = collision.drain,
                            damage = DRAIN_DAMAGE,
                            stamina = DRAIN_COUNTER,
                            hit_mod = 0,
                        })
                    end
                end
            end
            if s.active_phase and field.valid(me.panel_x, me.panel_y) then
                c:present()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type MaskActState = { startup: number, channel: number }

local function make_poison_action(id: string, wide: boolean): Action
    return new.action {
        id = id,
        state = { startup = "i16", channel = "u16" },
        update = function(me: Object, s: MaskActState)
            if me.step == 0 then
                me:open_counter_window()
                me:set_animation(anims.idle(me))
                me:set_status("using_action", true)
                local m = battle.spawn(POISMASK_OBJ)
                if m then
                    m.panel_x, m.panel_y = me.panel_x, me.panel_y
                    m.alliance, m.flip = me.alliance, 0
                    m:set_damage_word(0)
                    m.related1 = me
                    ;(m.state :: MaskObjState).wide = wide
                    me.related1 = m
                end
                -- `1`f step 0 + `56`f startup = `57`f startup + `1200`f channel = `1257`f max!
                s.startup = 56
                s.channel = 1200
                me.step, me.step_init = 4, 0
            elseif me.step == 4 then
                if s.startup > 0 then
                    s.startup -= 1
                    return
                end
                s.channel -= 1
                if s.channel == 0 or not me:held("a") then
                    local m = me.related1
                    if m and m.active then
                        (m.state :: MaskObjState).destroyed = true
                    end
                    me.related1 = nil
                    me:exit_attack()
                end
            else
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 2. Catcher (136, `Atk67` `0x080B33A0`) & Mindbndr (137, `Atk01[5]` `0x080885F8`):
--    - Catcher: `"04-24"` UFO (`SFX 0xB0`, `z=16`) glides at `4 px/f` while homing vertically
--      toward the opponent (`±2 px/f`); colliding with an enemy Navi steals their remaining queued
--      chips (`mm_runtime[+0x08] = 10` at `0x08085194`), plays `SFX 0x123`, attaches the captured
--      chip graphic (`Eff29[1]` `"10-3c"` `anim 1`, `z_off = -16`), and ascends away (`z += 2 px/f`)!
--    - Mindbndr: `1`f/panel invisible hitscan wave (`SFX 0x6E`) dealing `30` Null + `180`f `Confuse`!
-- =============================================================================
type SimpleActState = { timer: number }

local CATCHER_CHIP_KIND = new.kind {
    id = "support/catcher-chip",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(CATCHER_CHIP_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local owner = me.related1
            if battle.over() or not owner or not owner.active or owner.lifecycle == "destroy" then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local op = owner.pos
            me.pos = Vec3.new(op.x, op.y, math.max(0, int.i32(op.z - 0x10_0000)))
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type CatcherUfoState = { retreating: boolean, vx: number }

local CATCHER_UFO_KIND = new.kind {
    id = "support/catcher-ufo",
    pool = "attack",
    state = { retreating = "bool", vx = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(CATCHER_UFO_SPRITE)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            -- AE2E `0x080B34A6`: the first update switches to `anim 1` (neutral -> smiling face, held); `anim 0` is the frown.
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            me.hp, me.max_hp = 1, 1
            local s = me.state :: CatcherUfoState
            s.retreating = false
            s.vx = me.facing * 0x04_0000
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision.self_damage = 0
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(ZAPRING_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            local s = me.state :: CatcherUfoState
            if battle.over() then
                c:set_region(nil)
                local chip_fx = me.related1
                if chip_fx and chip_fx.active then
                    chip_fx.visible = false
                    chip_fx:set_lifecycle("destroy")
                end
                me.related1 = nil
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                if not s.retreating then
                    c:present()
                end
                return
            end
            local dir = if me.alliance == 0 then 1 else -1
            if s.retreating then
                -- AE2E `0x080B359C`: decelerate horizontally (`vx -= dir * 0x2000`) and rise `z += 2 px/f` to `z = 160`!
                s.vx = int.i32(s.vx - dir * 0x2000)
                local pos = me.pos
                local nz = int.i32(pos.z + 0x02_0000)
                me.pos = Vec3.new(int.i32(pos.x + s.vx), pos.y, nz)
                if nz >= 0xA0_0000 then
                    c:set_region(nil)
                    local chip_fx = me.related1
                    if chip_fx and chip_fx.active then
                        chip_fx.visible = false
                        chip_fx:set_lifecycle("destroy")
                    end
                    me.related1 = nil
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me:update_sprite()
                return
            end

            -- AE2E `Atk67` (`0x080B360C..0x080B3632`): check body/obstacle contact FIRST (`0x3E000000`);
            -- only if no contact occurred does incoming damage (`total_damage > 0`) destroy the UFO
            -- with `SFX 0x6F` + `Eff00[0]` explosion (`0x080B345E`)!
            local opp_side = bit32.bxor(me.alliance, 1)
            local touched = false
            local stole = false
            local opp = battle.player(opp_side)
            if
                opp
                and opp.active
                and not opp:status("dead")
                and not opp:status("invisible")
                and not opp:status("submerged")
                and not opp:status("invulnerable")
                and opp.panel_x == me.panel_x
                and opp.panel_y == me.panel_y
            then
                touched = true
                -- AE2E `0x0808305E` + `0x0808518A`: steals opponent's remaining queued turn chips!
                local cur = battle.hand_cursor(opp_side)
                for slot = cur, 9 do
                    if battle.hand_entry(opp_side, slot, "chip") ~= nil then
                        stole = true
                        battle.set_hand_entry(opp_side, slot, "chip", nil)
                        battle.set_hand_entry(opp_side, slot, "damage", 0)
                        battle.set_hand_entry(opp_side, slot, "attack_bonus", 0)
                        battle.set_hand_entry(opp_side, slot, "charge_bonus", 0)
                    end
                end
                if opp.chips_held > 0 then
                    stole = true
                    opp.chips_held = 0
                end
            elseif bit32.btest(c.hit_flags, 0x3E000000) then
                touched = true
            end

            if touched then
                if stole then
                    battle.play_sound(CATCHER_STEAL_SOUND)
                    local chip_fx = battle.spawn(CATCHER_CHIP_KIND, Vec3.new(me.pos.x, me.pos.y, math.max(0, int.i32(me.pos.z - 0x10_0000))))
                    if chip_fx then
                        chip_fx.alliance = me.alliance
                        chip_fx.related1 = me
                        me.related1 = chip_fx
                    end
                end
                c:set_region(nil)
                s.retreating = true
                s.vx = dir * 0x02_0000
                me:update_sprite()
                return
            end

            if me:take_damage(0) < 0 then
                me.hp = 0
            end
            me:hit_spark()
            if me.hp == 0 then
                battle.play_sound(HIT_SOUND)
                battle.effect(me.pos, BLAST_FX)
                c:set_region(nil)
                local chip_fx = me.related1
                if chip_fx and chip_fx.active then
                    chip_fx.visible = false
                    chip_fx:set_lifecycle("destroy")
                end
                me.related1 = nil
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end

            -- Legacy Collection fix (E2-04): advance `vx` and home vertically at `±2 px/f` toward caster's own row!
            local owner = battle.player(me.alliance)
            local pos = me.pos
            local ny = pos.y
            if owner and owner.active and not owner:status("dead") then
                local dy = owner.pos.y - ny
                if dy > 0 then
                    ny = int.i32(ny + math.min(dy, 0x02_0000))
                elseif dy < 0 then
                    ny = int.i32(ny - math.min(-dy, 0x02_0000))
                end
            end
            me.pos = Vec3.new(int.i32(pos.x + s.vx), ny, pos.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local MINDBNDR_SHOT = projectile.variant {
    id = "support/mindbndr-shot",
    collision = { is = collision.attack, hits = collision.hits_navis },
    hit_mod = 0,
    element = "null",
    spark = sparks.stun,
    status = statuses.confuse,
}

local MINDBNDR_ACTION = new.action {
    id = "mindbndr/action",
    state = { timer = "u16" },
    update = function(me: Object, s: SimpleActState)
        if me.step == 0 then
            if me.step_init == 0 then
                me:set_animation(anims.buster_shoot(me))
                me:open_counter_window()
                me:set_status("using_action", true)
                me:set_navi_state("controllable", false)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 2 then
                battle.play_sound(BUSTER_SOUND)
                local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                me.attack_count = projectile_lib.fire(me, {
                    variant = MINDBNDR_SHOT,
                    damage = word,
                    z = 0x18_0000,
                })
                me.step, me.step_init = 4, 0
            end
        else
            if me.step_init == 0 then
                s.timer = me.attack_count
                me.step_init = 4
            end
            -- Unlock D-pad movement immediately after firing (matching buster recovery)!
            if me:can_move() then
                local dir = me:held_direction()
                if dir ~= 0 and me:step_target(dir) ~= nil then
                    me.chip_lockout = math.max(me.chip_lockout, 10)
                    me:exit_attack(true)
                    me:start_move(dir)
                    return
                end
            end
            s.timer -= 1
            if s.timer <= 0 then
                me.chip_lockout = math.max(me.chip_lockout, 10)
                me:set_navi_state("controllable", true)
                me:exit_attack()
            end
        end
    end,
}

local CATCHER_ACTION = new.action {
    id = "catcher/action",
    state = { timer = "u16" },
    update = function(me: Object, s: SimpleActState)
        if me.step_init == 0 then
            me:set_animation(anims.THROW_LOW)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 8 then
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) then
                local u = battle.spawn(CATCHER_UFO_KIND)
                if u then
                    u.panel_x, u.panel_y = sx, me.panel_y
                    u.alliance, u.flip = me.alliance, me.flip
                end
            end
        elseif s.timer >= 22 then
            me:exit_attack()
        end
    end,
}

local poismask: Chip = {
    action = make_poison_action("poismask/action", false),
    codes = { "D", "S", "U", "W", "Z", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local poisface: Chip = {
    action = make_poison_action("poisface/action", true),
    codes = { "P", "Q", "U", "W", "Y", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 30,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local catcher: Chip = {
    action = CATCHER_ACTION,
    codes = { "F", "I", "J", "N", "T", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 12,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local mindbndr: Chip = {
    action = MINDBNDR_ACTION,
    codes = { "D", "I", "M", "N", "T", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 38,
    damage = 30,
    hit_param = 0,
    lockout = 10,
    flags = { "standard_library", "library" },
}

return {
    poismask = poismask,
    poisface = poisface,
    catcher = catcher,
    mindbndr = mindbndr,
}
