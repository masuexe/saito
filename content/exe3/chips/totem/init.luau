--!strict

local collision = require("../rules/collision")
local element = require("@exelib/element")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local panels = require("@exelib/panels")
local HEAL_FX = new.effect { sprite = asset.sprite("heal"), anim = 0, palette = 0, steps = 16 }
local APPEAR_SOUND = asset.sound("appear")
local FLAMETHROWER_SOUND = asset.sound("flamethrower")
local RECOVER_SOUND = asset.sound("sfx-recover")
local TOTEM_SPRITE = asset.sprite("totem-obj")
local FLAME_SPRITE = asset.sprite("flame")

-- =============================================================================
-- 8. Totem1-3 (0x037..0x039): Family 0x39 (0x080B42B0) -> AtkObj 0x8C (0x080E8B5C).
--    Destructible 50-HP obstacle (`04-25` pal 0/1/2, class 1) on solid unoccupied panel ahead.
--    Cycles `tier` times (1 / 2 / 3): waits 30t -> fires row flame wave (`0c-10`, SFX 0x82) ->
--    waits 10t -> heals owner 120 HP (ROM 0x78) -> waits 100t -> next cycle or vanish.
-- =============================================================================
-- =============================================================================
-- 8. Totem1-3 (0x037..0x039): A6BE Family 57 (`0x080B42B0`) -> AtkObj `0x080E8B5C` + Flame `0x080D6FD0`:
--    - Instant non-dimming placement (`lockout = 16`, NO buster pose!): spawns `14-09` anim 1 warp-in ring
--      at `(x + facing, y, 16px)` + SFX `0x92` (`appear`) when solid & unoccupied!
--    - Obstacle: `04-25` pal 0/1/2, `shadow = "ground"`, `set_flip(alliance ^ 1)`, Wood body (`element = 4`), 50 HP.
--    - 4-anim rotation cycle (`tier` = 1/2/3 cycles):
--        * `anim 0` (or `anim 3` 11t spin-to-fire on cycle 2+) + 30t wait ->
--        * Spawns 3-panel continuous `0c-10` flame stream (`pos.x = cx - facing * 16px`, `pos.z = -20px`,
--          30t life per segment, chaining every 6t loop, `collision.attack`, `hit_mod = 3`, panel highlight,
--          SFX `0x82` at ticks 1 & 16) for 30t ->
--        * `anim 1` (8t spin from Fire face -> Heal face) + 10t wait ->
--          heals owner 120 HP (`0c-06` anim 0 on owner + SFX `0x72`) + 100t wait ->
--        * Despawns (`14-09` anim 0 warp-out ring) or spins back via `anim 3` (11t)!
-- =============================================================================
local TOTEM_WARP_IN_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 1, palette = 0, steps = 4 }
local TOTEM_WARP_OUT_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 4 }
local TOTEM_BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 }

type TotemFlameState = {
    life: number,
    arm_wait: number,
    chain_left: number,
}

local TOTEM_FLAME_KIND: Kind
TOTEM_FLAME_KIND = new.kind {
    id = "totem/totem-flame",
    pool = "attack",
    state = { life = "u8", arm_wait = "u8", chain_left = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: TotemFlameState
            me.visible = true
            local sprite = me.sprite
            sprite:load(FLAME_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0
            sprite:set_animation(0)
            sprite:step()
            me:set_coordinates_from_panel()
            -- ROM 0x080E8CB4..0x080E8CB8 + 0x080D700E..0x080D7028 (`0x080D706C` = 16px):
            -- `pos.x = cx - facing * 16px`, `pos.z = -20px` (lowers `-35px` OAM flame to Totem's mouth!).
            me.pos = Vec3.new(int.i32(me.pos.x - me.facing * 0x10_0000), me.pos.y, -0x14_0000)
            me.element = 1 -- fire
            s.life = 30
            s.arm_wait = 6
            if not me:create_collision() then
                me:free()
                return
            end
            local c = me.collision
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            c:set_region(nil)
            c:set_hit_effect(sparks.fire)
            c:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                c:present()
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: TotemFlameState
            s.life -= 1
            if s.life <= 0 then
                c:set_region(nil)
                me.visible = false
                c:present()
                me:set_lifecycle("destroy")
                return
            end
            if s.arm_wait > 0 then
                s.arm_wait -= 1
                if s.arm_wait == 0 then
                    c:set_region(regions.single)
                    if s.chain_left > 1 then
                        local nx = me.panel_x + me.facing
                        if field.valid(nx, me.panel_y) then
                            local nxt = battle.spawn(TOTEM_FLAME_KIND)
                            if nxt then
                                nxt.panel_x, nxt.panel_y = nx, me.panel_y
                                nxt.alliance, nxt.flip = me.alliance, me.flip
                                nxt.element = 1
                                nxt:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                                ;(nxt.state :: TotemFlameState).chain_left = s.chain_left - 1
                            end
                        end
                    end
                end
            end
            if c.region ~= nil then
                field.highlight(me.panel_x, me.panel_y)
            end
            me:update_sprite()
            c:present()
        else
            me:destroy()
        end
    end,
}

type TotemState = {
    tier: number,
    cycles_left: number,
    phase: number,
    wait: number,
    sfx_cd: number,
}

local function totem_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), TOTEM_WARP_OUT_FX)
    me.visible = false
    me:set_lifecycle("destroy")
end

local TOTEM_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, panels.SOLID, panels.OCCUPIED) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
        local s = me.state :: TotemState
        s.phase = 0
        s.wait = 30
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = totem_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.knocked_back,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        if battle.dimmed() then
            return
        end
        local s = me.state :: TotemState
        if s.phase == 0 then
            -- Wait on Fire face (`anim 0` on cycle 1 = 30t; `anim 3` 11t spin + 30t = 41t on cycle 2+!).
            s.wait -= 1
            if s.wait <= 0 then
                me.anim, me.anim_loaded = 0, 0xFF
                local fx = me.panel_x + me.facing
                if field.valid(fx, me.panel_y) then
                    local f = battle.spawn(TOTEM_FLAME_KIND)
                    if f then
                        f.panel_x, f.panel_y = fx, me.panel_y
                        f.alliance, f.flip = me.alliance, me.flip
                        f.element = 1
                        f:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        ;(f.state :: TotemFlameState).chain_left = 3
                    end
                end
                s.phase = 1
                s.wait = 30
                s.sfx_cd = 1
            end
        elseif s.phase == 1 then
            -- 30t Fire Breath (`0x080E8CD8`): SFX `0x82` every 15 ticks, then spin to Heal face (`anim 1`, 8t)!
            s.sfx_cd -= 1
            if s.sfx_cd <= 0 then
                s.sfx_cd = 15
                battle.play_sound(FLAMETHROWER_SOUND)
            end
            s.wait -= 1
            if s.wait <= 0 then
                me.anim, me.anim_loaded = 1, 0xFF
                s.phase = 2
                s.wait = 8 + 10
            end
        elseif s.phase == 2 then
            -- 8t `anim 1` spin + 10t pause (`0x080E8D28..0x080E8D74`) -> heal owner 120 HP + `0c-06` + SFX `0x72`!
            s.wait -= 1
            if s.wait <= 0 then
                local owner = battle.player(me.alliance)
                if owner and not owner:status("dead") then
                    owner:heal(120, true)
                    battle.effect(owner.pos, HEAL_FX)
                    battle.play_sound(RECOVER_SOUND)
                end
                s.phase = 3
                s.wait = 100
            end
        else
            -- 100t post-heal pause (`0x080E8D76..0x080E8DAC`): despawn or `anim 3` (11t) spin back to Fire face!
            s.wait -= 1
            if s.wait <= 0 then
                s.cycles_left -= 1
                if s.cycles_left == 0 then
                    me:set_action(2)
                else
                    me.anim, me.anim_loaded = 3, 0xFF
                    s.phase = 0
                    s.wait = 11 + 30
                end
            end
        end
    end,
}

local TOTEM_KIND = new.kind {
    id = "totem/totem",
    pool = "attack",
    state = { tier = "u8", cycles_left = "u8", phase = "u8", wait = "u8", sfx_cd = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: TotemState
            me.visible = true
            local sprite = me.sprite
            sprite:load(TOTEM_SPRITE)
            -- ROM 0x080E8B90: `04-25` part 0 is a 32x16 ground shadow (`shadow = "ground"`), Wood body (`0x080E8BC0`).
            sprite.shadow = "ground"
            sprite.palette = math.max(0, s.tier - 1)
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0
            sprite:set_animation(0)
            sprite:step()
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 4 -- Wood body
            me.hp, me.max_hp = 50, 50
            s.cycles_left = s.tier
            s.phase = 0
            s.wait = 30
            s.sfx_cd = 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_body, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            local fn0 = TOTEM_ACTIONS[0]
            if fn0 then
                fn0(me)
            end
            if me.has_collision then
                me.collision:present()
            end
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me, "keeps_damage")
            me:hit_spark()
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = TOTEM_ACTIONS[a]
                if fn then
                    fn(me)
                end
            end
            me:update_sprite()
            if me.has_collision then
                me.collision:present()
            end
        else
            me:destroy()
        end
    end,
}

local function make_totem_action(id: string, tier: number): Action
    return new.action {
        id = id,
        update = function(me: Object)
            -- ROM 0x080B42B0: instant spawn + `14-09` anim 1 ring + 16t chip lockout (NO buster pose!).
            local tx = me.panel_x + me.facing
            local ty = me.panel_y
            local cx = (40 * tx - 140) * 0x10000
            local cy = (24 * ty - 20) * 0x10000
            battle.effect(Vec3.new(cx, cy, 0x10_0000), TOTEM_WARP_IN_FX)
            if field.valid(tx, ty) and field.check(tx, ty, panels.SOLID, panels.OCCUPIED) then
                local o = battle.spawn(TOTEM_KIND)
                if o then
                    o.panel_x, o.panel_y = tx, ty
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 4
                    local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    o:set_damage_word(damage)
                    ;(o.state :: TotemState).tier = tier
                    obstacle.register(o, me.alliance, 1)
                    battle.play_sound(APPEAR_SOUND)
                end
            end
            me:exit_attack()
        end,
    }
end

local chips: { [string]: Chip } = {
    totem1 = {
        action = make_totem_action("totem1/action", 1),
        codes = { "G", "H", "M", "O", "V" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 0,
        mb = 29,
        damage = 100,
        hit_param = 0,
        lockout = 16,
        flags = { "has_damage", "standard_library", "library" },
    },
    totem2 = {
        action = make_totem_action("totem2/action", 2),
        codes = { "A", "C", "E", "T", "Z" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 1,
        mb = 38,
        damage = 140,
        hit_param = 0,
        lockout = 16,
        flags = { "has_damage", "standard_library", "library" },
    },
    totem3 = {
        action = make_totem_action("totem3/action", 3),
        codes = { "D", "I", "K", "N", "Q" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 2,
        mb = 47,
        damage = 180,
        hit_param = 0,
        lockout = 16,
        flags = { "has_damage", "standard_library", "library" },
    },
}

return chips
