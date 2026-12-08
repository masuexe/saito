--!strict

local collision = require("../rules/collision")
local element = require("@exelib/element")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local statuses = require("../rules/status")
local FLASHMAN_SOUND = asset.sound("flashman-flash") -- A6BE 0xC5

-- =============================================================================
-- 4. Panic (0x029): A6BE Family 0x38 (`0x080B4262`).
--    Instant 1-tick action (`lockout = 16`): ALWAYS flashes screen (`variant = 0`, 16t) + SFX `0xC5`.
--    **ONLY if user is Confused OR has Level-3 Movement NaviCust Bug (`move_bug == 0x20`)** does it
--    fire field-wide Confuse pulse (`element = 5`, `guard_breaking`, `hit_effect = nil`, `statuses.confuse`)!
-- =============================================================================
local PANIC_ACTION = new.action {
    id = "panic/action",
    update = function(me: Object)
        if me:status("confused") or (battle.navi(me.alliance).move_bug :: number?) == 0xFF then
            battle.hitbox(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 5,
                z = 0,
                region = regions.field,
                hit_effect = nil,
                target = collision.hits_navis,
                self_type = collision.piercing_break,
                damage = 0,
                hit_mod = 0,
                status = statuses.confuse_960,
            })
        end
        battle.palette_flash(0, 16, true, true)
        battle.play_sound(FLASHMAN_SOUND)
        me:exit_attack()
    end,
}

local chips: { [string]: Chip } = {
    panic = {
        action = PANIC_ACTION,
        codes = { "A", "C", "L", "R", "Z", "*" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 2,
        mb = 14,
        damage = 0,
        hit_param = 0,
        lockout = 16,
        flags = { "standard_library", "library" },
    },
}

return chips
