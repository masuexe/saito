--!strict

local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local element = require("@exelib/element")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")
local panels = require("@exelib/panels")
local U = {
    air_gust = require("../objects/air_gust"),
    rising_bubble = require("../objects/rising_bubble"),
    team_shot_puff_fx = new.effect { sprite = asset.sprite("immobilized"), anim = 2, palette = 0, steps = 4 },
    fireratn_die_fx = new.effect { sprite = asset.sprite("immobilized"), anim = 4, palette = 0, steps = 4 },
    hit_sound = asset.sound("hit"), -- A6BE 0x6F
    cannon_sound = asset.sound("cannon"), -- A6BE 0x74
    damage_bonus_sound = asset.sound("damage-bonus"), -- A6BE 0xED
    team_shot_sprite = asset.sprite("team-shot"),
    rockarm_immobilize = { statuses.immobilize_30, statuses.immobilize_60, statuses.immobilize } :: { Status },
}
local HEAL_FX = new.effect { sprite = asset.sprite("heal"), anim = 0, palette = 0, steps = 16 }
local INST_WARP_IN_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 1, palette = 0, steps = 4 }
local INST_WARP_OUT_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 4 }
local function inst_dim_effect(pos: Vec3, fx_spec: Effect)
    local fx = battle.effect(pos, fx_spec)
    if fx then
        fx.run_while_dimmed = true
    end
end
local APPEAR_SOUND = asset.sound("appear")
local ARRIVE_SOUND = asset.sound("arrive")
local RECOVER_SOUND = asset.sound("sfx-recover")
local TEAM_SPRITE = asset.sprite("team-ally")
local TEAM_SHOT_SPRITE = asset.sprite("team-shot")
local TEAM_SHOT_PUFF_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 2, palette = 0, steps = 4 }
local CANNON_SOUND = asset.sound("cannon") -- A6BE 0x74

-- Team1 projectile (`Atk 0x49` `0x080DF034`, 10 HP destructible, `collision.own_body`, `hit_mod = 2`, flies forward!)
type TeamShotState = { stage: number, ticks: number, speed_lvl: number }

local TEAM_SHOT_KIND = new.kind {
    id = "team/team-shot",
    pool = "attack",
    state = { stage = "u8", ticks = "u8", speed_lvl = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(TEAM_SHOT_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x05_0000)
            me.element = 0
            me.hp, me.max_hp = 10, 10
            local s = me.state :: TeamShotState
            s.stage = 0
            s.ticks = 36
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.own_body, collision.hit_by_other_side, 2)
            me.collision:set_hit_effect(sparks.plain)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local taken = 0
            for e = 0, 4 do
                taken += c:element_damage(e)
            end
            if taken > 0 then
                me:subtract_hp(taken)
                if me.hp > 0 then
                    me.sprite.white = true
                    battle.play_sound(U.hit_sound)
                end
            end
            local s = me.state :: TeamShotState
            if me.hp == 0 or (s.stage == 1 and bit32.btest(c.hit_flags, 0x3E000002)) then
                c:set_region(nil)
                battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), TEAM_SHOT_PUFF_FX)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.stage == 0 then
                s.ticks -= 1
                if s.ticks <= 0 then
                    me.anim, me.anim_loaded = 1, 0xFF
                    c:set_region(regions.single)
                    s.stage = 1
                end
            else
                local step_t = ({ 10, 8, 7, 6, 5 })[s.speed_lvl + 1] or 10
                local vx = me.facing * int.tdiv(0x28_0000, step_t)
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + vx), p.y, p.z)
                local nx, _ = field.panel_at(me.pos.x, me.pos.y, me.alliance)
                me.panel_x = nx
                if not field.valid(nx, me.panel_y) then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                c.panel_x, c.panel_y = nx, me.panel_y
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local TEAM1_CDS: { number } = { 60, 35, 30, 25, 20 }

type TeamObjState = {
    mode: number,
    started: boolean,
    cd: number,
    speed_lvl: number,
    scan_row: number,
    blink_cd: number,
    last_owner_hp: number,
}

local function team_pick_target(me: Object, s: TeamObjState): (number?, number?)
    -- ROM 0x080E906E: cycles rows 1->2->3->1, picking frontmost solid panel owned by opponent!
    local opp_side = bit32.bxor(me.alliance, 1)
    local start_x = if me.alliance == 0 then 1 else 6
    local end_x = if me.alliance == 0 then 6 else 1
    local step_x = if me.alliance == 0 then 1 else -1
    for _ = 1, 3 do
        s.scan_row = (s.scan_row % 3) + 1
        local row = s.scan_row
        for x = start_x, end_x, step_x do
            local p = field.panel(x, row)
            if p and p.alliance == opp_side and field.solid(x, row) then
                return x, row
            end
        end
    end
    return nil, nil
end

local function team_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    -- ROM 0x080E900A: always spawns warp-out ring `SimpleFx 0x02` (`z+20px`), no explosion even at 0 HP!
    battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), INST_WARP_OUT_FX)
    me.visible = false
    me:set_lifecycle("destroy")
end

local TEAM_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, panels.SOLID, panels.OCCUPIED) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = team_destroy,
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
        local s = me.state :: TeamObjState
        if not s.started then
            -- ROM 0x080E8F0E..0x080E8F58: wait `04-26` anim 0 completion + `5t` before entering fire/watch mode!
            if me.sprite.steps < 15 then
                return
            end
            s.cd -= 1
            if s.cd > 0 then
                return
            end
            s.started = true
            if s.mode == 1 then
                s.cd = 30
            end
            return
        end
        local owner = battle.player(me.alliance)
        local took_damage = false
        if owner and not owner:status("dead") then
            if owner.hp < s.last_owner_hp then
                took_damage = true
                if s.speed_lvl < 4 then
                    s.speed_lvl += 1
                end
            end
            s.last_owner_hp = owner.hp
        end
        if s.mode == 1 then
            if s.cd > 1 then
                s.cd -= 1
                return
            end
            local tx, ty = team_pick_target(me, s)
            if tx ~= nil and ty ~= nil then
                local shot = battle.spawn(TEAM_SHOT_KIND)
                if shot then
                    shot.panel_x, shot.panel_y = tx, ty
                    shot.alliance, shot.flip = me.alliance, me.flip
                    shot:set_damage_word(int.u32(bit32.bor(math.max(10, me.damage), bit32.lshift(me.stamina, 16))))
                    ;(shot.state :: TeamShotState).speed_lvl = s.speed_lvl
                end
                battle.play_sound(ARRIVE_SOUND)
            end
            s.cd = TEAM1_CDS[s.speed_lvl + 1] or 20
        else
            -- Team2 (`0x080E8FB0`): 60t white flash cooldown; when owner takes damage & HP <= 25% max HP, heals 500 HP + `0c-06` + `0x72`!
            if s.blink_cd > 0 then
                s.blink_cd -= 1
                me.sprite.white = bit32.btest(s.blink_cd, 2)
            end
            if took_damage and owner and not owner:status("dead") and owner.hp > 0 and owner.hp <= math.floor(owner.max_hp / 4) then
                owner:heal(500, true)
                battle.effect(owner.pos, HEAL_FX)
                battle.play_sound(RECOVER_SOUND)
                s.blink_cd = 60
                me.sprite.white = true
            end
        end
    end,
}

local TEAM_KIND = new.kind {
    id = "team/team-ally",
    pool = "attack",
    state = { mode = "u8", started = "bool", cd = "u8", speed_lvl = "u8", scan_row = "u8", blink_cd = "u8", last_owner_hp = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: TeamObjState
            me.visible = true
            local sprite = me.sprite
            sprite:load(TEAM_SPRITE)
            -- ROM 0x080E8E48: `04-26` part 0 is a 32x16 ground shadow (`shadow = "ground"`), `own_body` (`keeps_damage`).
            sprite.shadow = "ground"
            sprite.palette = if s.mode == 2 then 4 else 0
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 40, 40
            me.timer = if s.mode == 2 then 600 else 300
            s.started = false
            s.cd = 5
            s.speed_lvl = 0
            s.scan_row = 0
            s.blink_cd = 0
            local owner = battle.player(me.alliance)
            s.last_owner_hp = if owner then owner.hp else 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_body, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            local fn0 = TEAM_ACTIONS[0]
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
            obstacle.tick_lifetime(me)
            local a = obstacle.react(me, "breaks")
            if a then
                local fn = TEAM_ACTIONS[a]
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

type TeamState = { mode: number, tx: number, ty: number }

local TEAM_CTRL = new.kind {
    id = "team/team-controller",
    pool = "effect",
    state = { mode = "u8", tx = "i8", ty = "i8" },
    update = dimming_chips.phases {
        name = "Team",
        effect = function(me: Object)
            local s = me.state :: TeamState
            if me.phase == 0 then
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local ux = if user then user.panel_x else me.panel_x
                local uy = if user then user.panel_y else me.panel_y
                local tx, ty = ux + dir, uy
                s.tx, s.ty = tx, ty
                local cx = (40 * tx - 140) * 0x10000
                local cy = (24 * ty - 20) * 0x10000
                inst_dim_effect(Vec3.new(cx, cy, 0x10_0000), INST_WARP_IN_FX)
                battle.play_sound(APPEAR_SOUND)
                me.timer = 2
                me.phase = 4
                return
            elseif me.phase == 4 then
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t > 0 then
                    return
                end
                local tx, ty = s.tx, s.ty
                if field.valid(tx, ty) and field.check(tx, ty, panels.SOLID, panels.OCCUPIED) then
                    local o = battle.spawn(TEAM_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = me.alliance, 0
                        o.run_while_dimmed = true
                        o:set_damage_word(dimming_chips.damage_plus(me, 0))
                        ;(o.state :: TeamObjState).mode = s.mode
                        obstacle.register(o, me.alliance, 1)
                    end
                else
                    local cx = (40 * tx - 140) * 0x10000
                    local cy = (24 * ty - 20) * 0x10000
                    inst_dim_effect(Vec3.new(cx, cy, 0x10_0000), INST_WARP_OUT_FX)
                end
                me.timer = 30
                me.phase = 8
                return
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function team_hook(mode: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(TEAM_CTRL, user, spec, true)
        if o then
            local st = o.state :: TeamState
            st.mode = mode
        end
        return o
    end
end

local chips: { [string]: Chip } = {
    team1 = {
        codes = { "A", "C", "E", "T", "Z", "*" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 1,
        mb = 16,
        damage = 10,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = team_hook(1),
    },
    team2 = {
        codes = { "D", "L", "P", "S", "Z", "*" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 1,
        mb = 20,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "standard_library", "library" },
        dimming = team_hook(2),
    },
}

return chips
