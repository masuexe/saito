--!strict
-- EXE3 AirShot1, AirShot2, AirShot3 (compat/chips.toml IDs 0x004..0x006).
-- A6BE Family 25 (`0x080B2558`) -> AttackObj #1 var `0x0C` (`0x080D5D14`):
--   - MegaMan anim `0x38` (10t total, fires on tick 2), weapon `0c-05` anim 0, SFX `0x74` (`cannon`) on tick 2.
--   - Traveling 1-panel/tick Null projectile (`z = 0x18_0000`, `hit_mod = 4` heavy stagger ignoring SuperArmor,
--     `sparks.impact`). Pushes hit enemy/obstacle back 1 panel ONLY when collision actually connects!

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local SHOOTER_LOOK = attachment.look { sprite = asset.sprite("air-shooter"), palette = 0 }
local FIRE_SOUND = asset.sound("cannon") -- A6BE 0x080B25B8 = 0x74

local SOLID_PANEL = 0x10
local OCCUPIED_PANEL = 0x0F880080

local function push_back_on_hit(proj: Object, tx: number, ty: number)
    local opp_side = bit32.bxor(proj.alliance, 1)
    for _, opp in battle.alive_actors(opp_side) do
        if opp.panel_x == tx and opp.panel_y == ty and not opp:status("dead") then
            local nx = opp.panel_x + proj.facing
            if field.valid(nx, ty) then
                local p = field.panel(nx, ty)
                if p and p.alliance == opp.alliance and field.check(nx, ty, SOLID_PANEL, OCCUPIED_PANEL) and opp:can_move() then
                    opp.panel_x = nx
                    opp.future_panel_x, opp.future_panel_y = nx, ty
                    opp:set_coordinates_from_panel()
                    opp:update_collision_panels()
                end
            end
        end
    end
end

local AIRSHOT_PROJ_KIND = new.kind {
    id = "airshot/projectile",
    pool = "attack",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = false
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.pushing, collision.hits_navis, 4)
            me.collision:set_hit_effect(sparks.impact)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                push_back_on_hit(me, me.panel_x, me.panel_y)
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local nx = me.panel_x + me.facing
            if not field.valid(nx, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            me.panel_x = nx
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
        else
            me:destroy()
        end
    end,
}

type AirShotState = { timer: number }

local function make_airshot_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: AirShotState)
            if me.step_init == 0 then
                me:set_animation(anims.AIRSHOT)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, SHOOTER_LOOK, "related", 0)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 2 then
                battle.play_sound(FIRE_SOUND)
                local tx = me.panel_x + me.facing
                if field.valid(tx, me.panel_y) then
                    local proj = battle.spawn(AIRSHOT_PROJ_KIND)
                    if proj then
                        proj.panel_x, proj.panel_y = tx, me.panel_y
                        proj.alliance, proj.flip = me.alliance, me.flip
                        proj.element = 0 -- ROM 0x080B25D4: Null element (does NOT strip Auras/Barriers)
                        proj:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    end
                end
            end
            if s.timer >= 10 then
                me.related1 = nil
                me.overlay = nil
                me:exit_attack()
            end
        end,
    }
end

local airshot1: Chip = {
    codes = { "*" },
    element = "null",
    family = "wind",
    class = "standard",
    rarity = 0,
    mb = 4,
    damage = 20,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
    action = make_airshot_action("airshot1/action"),
}

local airshot2: Chip = {
    codes = { "*" },
    element = "null",
    family = "wind",
    class = "standard",
    rarity = 1,
    mb = 12,
    damage = 30,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
    action = make_airshot_action("airshot2/action"),
}

local airshot3: Chip = {
    codes = { "*" },
    element = "null",
    family = "wind",
    class = "standard",
    rarity = 1,
    mb = 18,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
    action = make_airshot_action("airshot3/action"),
}

return {
    airshot1 = airshot1,
    airshot2 = airshot2,
    airshot3 = airshot3,
}
