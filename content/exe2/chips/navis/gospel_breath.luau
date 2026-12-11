--!strict
-- AE2E `Atk96_GospelBreath` (`0x080B9564`, spawner `0x080B97B6`):
-- Shared by `FireGspl..WoodGspl` (`Act57` `sub=0..3`) and `Darkness` PA (`Act57` `sub=4`).
-- Spawns 3 cascading columns (`col = 0, 1, 2`, `3`f apart):
--   - `col == 0`: single panel `(gx + dir, 2)`, `z = 0`, `anim 0` (`6`f) -> `anim 1` (`180`f) -> `anim 2` (`8`f)
--   - `col == 1..2`: `1x3` column `(gx + (col + 1)*dir, 1..3)`, `z = -10`, `anim 3` (`180`f) -> `anim 4` (`8`f)
-- Palette on `10-60` (`0x080B9618`): `0` Fire, `1` Aqua, `2` Elec, `3` Wood, `4` Darkness.
-- Collision (`0x080B95E2`, `byte5 = 1`): `collision.breaking` (`Mask 0x0A`), `hit_mod = 3`, hits once per column.

local collision = require("../../rules/collision")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")

local GOSPEL_BREATH_SPRITE = asset.sprite("gospel-breath")

type GospelBreathState = {
    col: number,
    pal: number,
    spread_timer: number,
    life: number,
    stage: number,
    hit_once: boolean,
}

local GOSPEL_BREATH_KIND: Kind

local function spawn_gospel_breath_seg(
    owner: Object,
    col: number,
    px: number,
    py: number,
    elem: number,
    pal: number,
    damage_word: number
): Object?
    if not field.valid(px, py) then
        return nil
    end
    local seg = battle.spawn(GOSPEL_BREATH_KIND)
    if not seg then
        return nil
    end
    seg.panel_x, seg.panel_y = px, py
    seg.alliance, seg.flip = owner.alliance, owner.flip
    seg.element = elem
    seg.run_while_dimmed = true
    seg:set_damage_word(damage_word)
    local s = seg.state :: GospelBreathState
    s.col = col
    s.pal = pal
    return seg
end

GOSPEL_BREATH_KIND = new.kind {
    id = "navis/gospel-breath",
    pool = "attack",
    state = { col = "u8", pal = "u8", spread_timer = "u8", life = "u8", stage = "u8", hit_once = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: GospelBreathState
        if l == "init" then
            if not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(GOSPEL_BREATH_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            sp.palette = s.pal
            me:set_coordinates_from_panel()
            if s.col == 0 then
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me.anim, me.anim_loaded = 0, 0xFF
                s.stage = 0
                me.timer = 0
            else
                me.pos = Vec3.new(me.pos.x, me.pos.y, -0x0A_0000)
                me.anim, me.anim_loaded = 3, 0xFF
                s.stage = 1
                me.timer = 0
            end
            s.spread_timer = 3
            s.life = 180
            s.hit_once = false
            me.run_while_dimmed = true
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.breaking, collision.hits_navis, 3)
            me.collision:set_hit_effect(if me.element == 0 then sparks.breaking else sparks.of_element(me.element))
            me.collision:set_region(if s.col == 0 then regions.single else regions.wide)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if not s.hit_once and c.hit_flags ~= 0 then
                me:hit_spark()
                s.hit_once = true
                c:set_region(nil)
            end

            -- AE2E `0x080B9790`: highlight covered panel(s) while active (`stage < 2`).
            if s.stage < 2 then
                field.highlight(me.panel_x, me.panel_y)
                if s.col > 0 then
                    if field.valid(me.panel_x, me.panel_y - 1) then
                        field.highlight(me.panel_x, me.panel_y - 1)
                    end
                    if field.valid(me.panel_x, me.panel_y + 1) then
                        field.highlight(me.panel_x, me.panel_y + 1)
                    end
                end
            end

            if s.stage == 0 then
                -- `col == 0` startup `anim 0` (`6E`, 3 frames) -> `anim 1` (`8L`).
                me.timer += 1
                if me.timer >= 6 then
                    me.anim, me.anim_loaded = 1, 0xFF
                    s.stage = 1
                end
            elseif s.stage == 1 then
                if s.spread_timer > 0 then
                    s.spread_timer -= 1
                    if s.spread_timer == 0 and s.col < 2 then
                        local dir = if me.alliance == 0 then 1 else -1
                        local word = int.u32(me.damage + me.stamina * 0x10000)
                        spawn_gospel_breath_seg(me, s.col + 1, me.panel_x + dir, me.panel_y, me.element, s.pal, word)
                    end
                end
                s.life -= 1
                if s.life <= 0 then
                    c:set_region(nil)
                    me.anim, me.anim_loaded = if s.col == 0 then 2 else 4, 0xFF
                    me.timer = 8
                    s.stage = 2
                end
            else
                me.timer -= 1
                if me.timer <= 0 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end

            if not s.hit_once and s.stage < 2 then
                c:present()
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local M = {}

function M.spawn(owner: Object, px: number, py: number, elem: number, pal: number, damage_word: number): Object?
    return spawn_gospel_breath_seg(owner, 0, px, py, elem, pal, damage_word)
end

return M
