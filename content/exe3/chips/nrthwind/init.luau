--!strict

local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local element = require("@exelib/element")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local WIND_SOUND = asset.sound("nrthwind")
local AIR_GUST_SPRITE = asset.sprite("air-gust")
local WIND_ELEM = element.byte("null", { "wind" })
local function dim_hitbox(owner: Object, spec: HitboxSpec)
    hitbox.dim(owner, spec)
end

-- =============================================================================
-- 2. NrthWind (0x0B1): Dimming 0x0F (`0x080F974C`) -> AtkObj 0x2C (`0x080DB404`) + EffObj 0x10 (`0x080EEF14`).
--    Blows diagonal `10-0f` wind streaks every 8t for 100t (`SFX 0xEF`), strips ALL barriers & auras
--    from both sides (`collision.wind_strip` vs `hits_both_sides`), then waits 30t before undimming!
-- =============================================================================
type WindStreakState = { ticks: number, vz: number }

local NRTHWIND_STREAK_KIND = new.kind {
    id = "nrthwind/nrthwind-streak",
    pool = "effect",
    state = { ticks = "u8", vz = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(AIR_GUST_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            local s = me.state :: WindStreakState
            s.ticks = 30
            s.vz = -0x06_8000
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: WindStreakState
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x10_0000), p.y, int.i32(p.z + s.vz))
            s.vz = int.i32(s.vz + 0x0000_3C00)
            s.ticks -= 1
            if s.ticks <= 0 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local NRTHWIND_CTRL = new.kind {
    id = "nrthwind/nrthwind-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "NrthWind",
        effect = function(me: Object)
            if me.phase_init == 0 then
                battle.play_sound(WIND_SOUND)
                me.timer = 100
                me.phase_init = 4
            end
            if me.phase_init == 4 then
                if me.timer < 100 and me.timer % 8 == 4 then
                    local rng = battle.rng_positive()
                    local x_px = if me.alliance == 0 then (bit32.band(rng, 0x1F) - 152) else (151 - bit32.band(rng, 0x1F))
                    local y_px = bit32.band(bit32.rshift(rng, 16), 0x7F) - 64
                    local st = battle.spawn(NRTHWIND_STREAK_KIND, Vec3.px(x_px, y_px, 40))
                    if st then
                        st.alliance, st.flip = me.alliance, me.flip
                        st.run_while_dimmed = true
                    end
                end
                me.timer -= 1
                if me.timer <= 0 then
                    -- ROM 0x080DB436 + 0x080AD890: wind_strip vs hits_navis clears barriers natively on hit opponents only.
                    dim_hitbox(me, {
                        panel_x = 3,
                        panel_y = 2,
                        element = WIND_ELEM,
                        z = 0,
                        region = regions.field,
                        hit_effect = nil,
                        target = collision.hits_navis,
                        self_type = collision.wind_strip,
                        damage = 0,
                        hit_mod = 0,
                    })
                    me.timer = 30
                    me.phase_init = 8
                end
                return
            end
            me.timer -= 1
            if me.timer <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local chips: { [string]: Chip } = {
    nrthwind = {
        codes = { "A", "C", "N", "S", "Z" },
        element = "null",
        family = "wind",
        class = "standard",
        rarity = 3,
        mb = 43,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "standard_library", "library" },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dimming_chips.spawn(NRTHWIND_CTRL, user, spec)
        end,
    },
}

return chips
