--!strict
-- EXE3 PanlOut1 and PanlOut3 (compat/chips.toml IDs 0x077..0x078).
-- Verified against A6BE Fam 22 (`0x080B22DC..0x080B23FA`):
--   - Tick 0: MegaMan anim `0x24` (`WEAPON_SWING`, 32t [END], frame 6 `[0x01]` starts on Tick 17),
--     attach `0c-07` (`panlout-tool`) anim 0.
--   - Tick 17: first checks `(panel_x + facing, panel_y)` for solid bit `0x10` (`0x080B2344`);
--     if missing/hole/off-grid, skips all panels (even for PanlOut3!). Otherwise for `dy = 0`
--     (`PanlOut1`) or `dy = -1..+1` (`PanlOut3`), spawns AttackObj #7 hitbox (`r4 = 0x090A0901`,
--     `r7 = 1` -> `collision.slash`, `hit_mod = 1`, `sparks.heavy`) and calls `0x0800B610`
--     (`field.break_empty`: breaks ONLY unoccupied solid panels, leaving occupied panels intact!).
--     Spawns `small-puff` `14-02` anim 1 (16t, SE `0x15` at `0x080EDBDC`, `flip = 0`) per broken panel and plays `0x7B` (`panel-crack`) once if any broke.
--   - Tick 32: attach `0c-07` anim 1 (5t) and switch MegaMan to `0x25` (`WEAPON_RETRACT`, 5t [END]).
--   - Tick 37: exit attack with `lockout = 10` (`0x080B23F0`).

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local panels = require("@exelib/panels")


local TOOL_LOOK = attachment.look { sprite = asset.sprite("panlout-tool"), palette = 0 }
local BREAK_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local CRACK_SOUND = asset.sound("panel-crack")

type PanlOutState = { phase: number }

local function make_panlout_action(id: string, three_rows: boolean): Action
    return new.action {
        id = id,
        state = { phase = "u8" },
        update = function(me: Object, s: PanlOutState)
            if me.step_init == 0 then
                me:set_animation(anims.PANLOUT)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, TOOL_LOOK, "related", 0)
                s.phase = 0
                me.step_init = 4
                return
            end

            if s.phase == 0 then
                if me.sprite.steps >= 17 then
                    local tx = me.panel_x + me.facing
                    local cy = me.panel_y
                    if field.valid(tx, cy) and field.check(tx, cy, panels.SOLID, 0) then
                        local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                        local dmg = bit32.band(word, 0xFFFF)
                        local stam = bit32.rshift(word, 16)
                        local y0 = if three_rows then cy - 1 else cy
                        local y1 = if three_rows then cy + 1 else cy
                        local any_broken = false
                        for py = y0, y1 do
                            if field.valid(tx, py) then
                                hitbox.spawn(me, {
                                    panel_x = tx,
                                    panel_y = py,
                                    element = 0,
                                    z = 0,
                                    region = regions.single,
                                    hit_effect = sparks.heavy,
                                    target = collision.hits_navis,
                                    self_type = collision.thrown,
                                    damage = dmg,
                                    stamina = stam,
                                    hit_mod = 1,
                                })
                                local p = field.panel(tx, py)
                                if p and p.kind ~= "metal" and field.check(tx, py, panels.SOLID, panels.OCCUPIED) then
                                    field.set_type(tx, py, "broken")
                                    local wx, wy = field.center(tx, py)
                                    battle.effect(Vec3.new(wx, wy, 0), BREAK_FX, 0)
                                    any_broken = true
                                end
                            end
                        end
                        if any_broken then
                            battle.play_sound(CRACK_SOUND)
                        end
                    end
                    s.phase = 1
                end
            elseif s.phase == 1 then
                if me.sprite.steps >= 32 then
                    attachment.attach(me, TOOL_LOOK, "related", 1)
                    me:set_animation(anims.PANLOUT_END)
                    s.phase = 2
                end
            else
                if me.sprite.steps >= 5 then
                    me.related1 = nil
                    me.overlay = nil
                    me:exit_attack()
                end
            end
        end,
    }
end

local panlout1: Chip = {
    codes = { "A", "B", "D", "L", "S", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 0,
    mb = 4,
    damage = 10,
    hit_param = 0,
    lockout = 10,
    flags = { "standard_library", "library" },
    action = make_panlout_action("panlout1/action", false),
}

local panlout3: Chip = {
    codes = { "C", "E", "N", "R", "Y", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 0,
    mb = 7,
    damage = 10,
    hit_param = 0,
    lockout = 10,
    flags = { "standard_library", "library" },
    action = make_panlout_action("panlout3/action", true),
}

return { panlout1 = panlout1, panlout3 = panlout3 }
