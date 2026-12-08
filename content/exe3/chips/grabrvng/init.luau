--!strict

local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local element = require("@exelib/element")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local panels = require("@exelib/panels")
local GRAB_COUNT_SOUND = asset.sound("program-advance-part") -- A6BE 0xE3
local GRAB_FALL_SOUND = asset.sound("grab-shot-fall") -- A6BE 0x78
local GRAB_LAND_SOUND = asset.sound("grab-shot-land") -- A6BE 0x79
local GRAB_SHOT_SPRITE = asset.sprite("grab-shot")
local GRAB_MARK_FX = new.effect { sprite = GRAB_SHOT_SPRITE, anim = 1, palette = 0, steps = 20 }
local function dim_hitbox(owner: Object, spec: HitboxSpec)
    hitbox.dim(owner, spec)
end

-- =============================================================================
-- 1. GrabBack (0x088) & GrabRvng (0x089): A6BE Dim 0x15 (`0x080F9DD0`) -> Atk 0x3C (`0x080DD450`).
--    Does **NOT** reclaim stolen panels! Counts stolen home panels (marking each with `0c-0e` anim 1
--    + SFX `0xE3`), then drops `stolen` sequential falling `0c-0e` strikes (z=256 at 8 px/t, 30t apart,
--    40/80 dmg each, `hit_mod = 3`, `sparks.heavy`, `0c-0e` anim 1 splash) onto every opponent actor!
-- =============================================================================
type GrabDropState = { stage: number, splash_ticks: number }

local GRAB_DROP_KIND = new.kind {
    id = "grabrvng/grab-drop",
    pool = "attack",
    state = { stage = "u8", splash_ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(GRAB_SHOT_SPRITE)
            -- ROM 0x080DD484: `0c-0e` part 0 is top-left quadrant (`shadow = "with_sprite"`, no hflip).
            sprite.shadow = "with_sprite"
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0x0100_0000)
            local s = me.state :: GrabDropState
            s.stage = 0
            s.splash_ticks = 0
            battle.play_sound(GRAB_FALL_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GrabDropState
            if s.stage == 0 then
                local p = me.pos
                local nz = int.i32(p.z - 0x08_0000)
                if nz <= 0 then
                    me.pos = Vec3.new(p.x, p.y, 0)
                    battle.play_sound(GRAB_LAND_SOUND)
                    dim_hitbox(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.heavy,
                        target = collision.hits_navis,
                        self_type = collision.thrown_piercing_break,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    -- ROM 0x080DD538: 1-tick delay before switching `0c-0e` to anim 1.
                    s.stage = 1
                else
                    me.pos = Vec3.new(p.x, p.y, nz)
                end
            elseif s.stage == 1 then
                me.anim, me.anim_loaded = 1, 0xFF
                s.stage = 2
                s.splash_ticks = 20
            else
                s.splash_ticks -= 1
                if s.splash_ticks <= 0 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type GrabRevState = { stolen: number, dropped: number, wait: number }

local GRAB_REVENGE_CTRL = new.kind {
    id = "grabrvng/grab-revenge-controller",
    pool = "effect",
    state = { stolen = "u8", dropped = "u8", wait = "u8" },
    update = dimming_chips.phases {
        name = "GrabRvng",
        effect = function(me: Object)
            local s = me.state :: GrabRevState
            if me.phase_init == 0 then
                local stolen = 0
                for py = 1, 3 do
                    for px = 1, 6 do
                        local p = field.panel(px, py)
                        if p and p.home == me.alliance and p.alliance ~= me.alliance then
                            stolen += 1
                            local cx, cy = field.center(px, py)
                            local fx = battle.effect(Vec3.new(cx, cy, 0), GRAB_MARK_FX)
                            if fx then
                                fx.run_while_dimmed = true
                            end
                        end
                    end
                end
                s.stolen = stolen
                s.dropped = 0
                s.wait = 30
                if stolen > 0 then
                    battle.play_sound(GRAB_COUNT_SOUND)
                    me.phase_init = 4
                else
                    me.phase_init = 8
                end
                return
            end
            if me.phase_init == 4 then
                s.wait -= 1
                if s.wait > 0 then
                    return
                end
                local opp_side = bit32.bxor(me.alliance, 1)
                local spawned_any = false
                for _, opp in battle.alive_actors(opp_side) do
                    if not opp:status("dead") then
                        spawned_any = true
                        local d = battle.spawn(GRAB_DROP_KIND)
                        if d then
                            d.panel_x, d.panel_y = opp.panel_x, opp.panel_y
                            d.alliance, d.flip = me.alliance, me.flip
                            d.run_while_dimmed = true
                            d:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        end
                    end
                end
                s.dropped += 1
                if not spawned_any or s.dropped >= s.stolen then
                    -- ROM 0x080F9E76 / 0x080F9E94: wait 30t after final drop spawn before undimming.
                    s.wait = 30
                    me.phase_init = 8
                else
                    s.wait = 30
                end
                return
            end
            s.wait -= 1
            if s.wait <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local chips: { [string]: Chip } = {
    grabback = {
        codes = { "A", "E", "I", "K", "N" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 2,
        mb = 10,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dimming_chips.spawn(GRAB_REVENGE_CTRL, user, spec)
        end,
    },
    grabrvng = {
        codes = { "C", "G", "P", "R", "Y" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 3,
        mb = 30,
        damage = 80,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dimming_chips.spawn(GRAB_REVENGE_CTRL, user, spec)
        end,
    },
}

return chips
