--!strict

local collision = require("../rules/collision")
local element = require("@exelib/element")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local statuses = require("../rules/status")
local SPICE_FX = new.effect { sprite = asset.sprite("spice-powder"), anim = 0, palette = 0, steps = 15 }
local SPICE_BLOOM_SOUND = asset.sound("spice-bloom") -- A6BE 0x10D

-- =============================================================================
-- 9. Spice1-3 (0x048..0x04A): A6BE Family 43 (`0x080B3972`) -> AtkObj 0x46 (`0x080DE6BC`):
--    - Instant non-dimming action (`lockout = 64`), MegaMan stays free in idle!
--    - Sweeps columns (`1..6` on Side 0, `6..1` on Side 1), skipping grassless columns in 0 ticks
--      (`0x080DE79E`), spawning `10-11` anim 0 (`SPICE_FX`, `z = 0`) + Wood `collision.attack`
--      (`hit_mod = 0`, `statuses.confuse` [480t], `hit_effect = nil`) + SFX `0x10D`, 8t between Grass columns!
-- =============================================================================
type SpiceSweepState = { col: number, wait: number }

local function spice_step_columns(me: Object, s: SpiceSweepState)
    while s.col >= 1 and s.col <= 6 do
        local hit_any = false
        for py = 3, 1, -1 do
            local p = field.panel(s.col, py)
            if p and p.kind == "grass" then
                hit_any = true
                battle.hitbox(me, {
                    panel_x = s.col,
                    panel_y = py,
                    element = 4, -- wood
                    z = 0,
                    region = regions.single,
                    hit_effect = nil,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 0,
                    status = statuses.confuse,
                })
                local cx, cy = field.center(s.col, py)
                battle.effect(Vec3.new(cx, cy, 0), SPICE_FX)
            end
        end
        s.col += me.facing
        if hit_any then
            battle.play_sound(SPICE_BLOOM_SOUND)
            if s.col < 1 or s.col > 6 then
                me:set_lifecycle("destroy")
            else
                s.wait = 8
            end
            return
        end
    end
    me:set_lifecycle("destroy")
end

local SPICE_SWEEP_KIND = new.kind {
    id = "spice/spice-sweep",
    pool = "attack",
    state = { col = "i8", wait = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: SpiceSweepState
            s.col = if me.alliance == 0 then 1 else 6
            s.wait = 0
            me:set_lifecycle("update")
            -- ROM 0x080DE6F8: executes first column scan on the spawn tick (`timer = 1 -> 0`)!
            spice_step_columns(me, s)
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: SpiceSweepState
            s.wait -= 1
            if s.wait <= 0 then
                spice_step_columns(me, s)
            end
        else
            me:destroy()
        end
    end,
}

local function make_spice_action(id: string): Action
    return new.action {
        id = id,
        update = function(me: Object)
            -- ROM 0x080B3972: spawns `AtkObj 0x46` immediately and sets `lockout = 64` (`0x40`).
            local o = battle.spawn(SPICE_SWEEP_KIND)
            if o then
                o.panel_x, o.panel_y = me.panel_x, me.panel_y
                o.alliance, o.flip = me.alliance, me.flip
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                o:set_damage_word(damage)
            end
            me:exit_attack()
        end,
    }
end

local chips: { [string]: Chip } = {
    spice1 = {
        action = make_spice_action("spice1/action"),
        codes = { "B", "D", "I", "S", "Z", "*" },
        element = "wood",
        family = "wood",
        class = "standard",
        rarity = 0,
        mb = 22,
        damage = 80,
        hit_param = 0,
        lockout = 64,
        flags = { "has_damage", "standard_library", "library" },
    },
    spice2 = {
        action = make_spice_action("spice2/action"),
        codes = { "C", "F", "I", "K", "R" },
        element = "wood",
        family = "wood",
        class = "standard",
        rarity = 1,
        mb = 34,
        damage = 110,
        hit_param = 0,
        lockout = 64,
        flags = { "has_damage", "standard_library", "library" },
    },
    spice3 = {
        action = make_spice_action("spice3/action"),
        codes = { "D", "F", "J", "O", "Q" },
        element = "wood",
        family = "wood",
        class = "standard",
        rarity = 2,
        mb = 46,
        damage = 140,
        hit_param = 0,
        lockout = 64,
        flags = { "has_damage", "standard_library", "library" },
    },
}

return chips
