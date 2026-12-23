--!strict
-- BR4J 0x119..0x122. Action 0x20 changes the controller, action 0x0C
-- runs a time freeze. Only the charged gun uses the hidden chip 0x182.
local attachment = require("../objects/attachment")
local glow = require("../objects/glow")
local panel_changer = require("../objects/panel_changer")
local sparks = require("../lib/sparks")
local collision = require("../rules/collision")
local dim = require("@exelib/dimming")
local operation = require("../rules/operation")
local regions = require("@exelib/regions")
local spawners = require("../lib/spawners")

local function command(id: string): Action
    return spawners.action {
        id = id .. "/action",
        spawn = function(user: Object, _element: number, _damage: number)
            local s = operation.of(user.alliance)
            if id == "marking" then
                s.mark_ticks = 600
                operation.reset_marking_sub(s)
            else
                s.mode = user.attack_chip
                s.mode_ticks = 360
                s.mode_sub = 0
                s.mode_timed = id ~= "finalgun"
                s.gun_ticks = if id == "finalgun" then operation.GUN_CHARGE else 0
            end
        end,
    }
end

local function controller(id: string, effect: (Object) -> ()): (Object, DimmingChipSpec) -> Object?
    local kind = new.kind {
        id = id .. "/controller",
        pool = "effect",
        state = { busy = "bool" },
        update = dim.phases { name = id, effect = effect },
    }
    return function(user: Object, spec: DimmingChipSpec): Object?
        return dim.spawn(kind, user, spec)
    end
end

-- Panel changer row 3 at 0x080AD354. Only FirePlus starts it.
local grass = panel_changer.change {
    panel = "grass",
    panels = "all",
    flicker = true,
    ticks = 64,
    sides = panel_changer.ANY,
    tick_sound = panel_changer.TICK_SOUND,
    change_sound = panel_changer.CHANGE_SOUND,
}

-- 0x080B3E30 clears all four counters before writing the selected one.
local function power(id: string, element: number): (Object, DimmingChipSpec) -> Object?
    return controller(id, function(me: Object)
        local state = me.state :: { busy: boolean }
        if me.phase_init == 0 then
            local s = operation.of(me.alliance)
            s.power_element = element
            s.power_ticks = 480
            if element == 0 then
                state.busy = panel_changer.spawn(me, me.panel_x, me.panel_y, grass, me) ~= nil
            end
            me.phase_init = 4
        end
        if not state.busy then
            dim.done(me)
        end
    end)
end

-- Both freeze actions use a copy of the user's sprite. Wait for that
-- actor to restore the user and release its holder before undimming.
local function animated(
    id: string,
    tick: (Object) -> (),
    opts: {
        init_anim: number?,
        layer_stepping: FormOverlayStepping?,
        skip_knightman_layer: boolean?,
    }?
): (Object) -> ()
    local actor = glow.make {
        id = id .. "/actor",
        init_anim = if opts then opts.init_anim else nil,
        layer_stepping = if opts then opts.layer_stepping else nil,
        skip_knightman_layer = if opts then opts.skip_knightman_layer else nil,
        no_junkman_shadow = true,
        act = function(me: Object)
            if me.phase_init == 0 then
                dimming.hide_user_sparing(glow.navi_of(me, id))
                me.timer = 0
                me.phase_init = 4
            end
            tick(me)
        end,
    }
    return function(me: Object)
        if me.phase_init == 0 then
            local spawned = actor.spawn(me, me)
            if spawned then
                spawned.damage = me.damage
                spawned.stamina = me.stamina
            end
            me.phase_init = 4
        end
        if not (me.state :: { busy: boolean }).busy then
            dim.done(me)
        end
    end
end

-- BR4J 0x0800C39E -> 0x0800C3BD[NaviStats +0x23]: per-navi all-black silhouette palette index.
local BLACK_PALETTE: { number } = {
    1, 2, 1, 2, 2, 1, 2, 2, 1, 2, 2, 1, 2, 1, 1, 2, 1, 1, 2, 1, 1, 2, 1,
}

local function black_weapon(me: Object)
    -- BR4J 0x08091004..0x0809103E: 61-tick countdown (60..=0), toggling between the
    -- navi's normal palette (`0x0800C9BC`) and its black silhouette palette (`0x0800C39E`)
    -- whenever bit 1 of the remaining count (`timer & 2`) is set, then 31-tick hold (`30..=0`).
    local navi = glow.navi_of(me, "blackweapon")
    if me.timer <= 60 then
        local black = BLACK_PALETTE[attachment.navi_index(me) + 1] or 1
        me.sprite.palette = if bit32.band(60 - me.timer, 2) ~= 0 then black else navi.sprite.palette
    end
    me.timer += 1
    if me.timer < 92 then
        return
    end
    local stats = battle.navi(me.alliance)
    stats.hp_drain = 6
    stats.charge = 4
    stats.rapid = 4
    operation.of(me.alliance).black_weapon = true
    glow.back(me)
    glow.done(me)
end

-- BR4J 0x080910E8 / 0x080911AC / 0x08091224: init tick stays in anim 0x0A,
-- then 12 shots of 14 ticks each (5 ticks in anim 0x12 firing on tick 1 with
-- muzzle flash cleared after tick 4, then 9-tick cooldown).
local shot = asset.sound("buster-shot")
local function barrage(me: Object)
    if me.timer == 0 then
        me.timer = 1
        return
    end
    local b = me.timer - 1
    if b >= 12 * 14 then
        (me.state :: { held: Object? }).held = nil
        glow.back(me)
        glow.done(me)
        return
    end
    local t = b % 14
    if t == 0 then
        me:set_animation(0x12)
    elseif t == 1 then
        battle.play_sound(shot)
        local enemy = battle.player(1 - me.alliance)
        if enemy ~= nil then
            local box = battle.hitbox(me, {
                panel_x = enemy.panel_x,
                panel_y = enemy.panel_y,
                element = 0,
                z = 0x10_0000,
                region = regions.single,
                hit_effect = sparks.charged,
                target = collision.hits_navis,
                self_type = collision.breaking,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 3,
            })
            if box then
                box.run_while_dimmed = true
            end
        end
        attachment.attach(me, attachment.muzzle_flash, "held", attachment.navi_index(me), true)
    elseif t == 4 then
        (me.state :: { held: Object? }).held = nil
    end
    me.timer += 1
end

return {
    marking = {
        codes = { "A" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 4,
        mb = 10,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "library" },
        real_op_free = true,
        action = command("marking"),
        auto_battle = { class = "into_reach", range = "ahead_then_column" },
    } :: Chip,
    cannonmode = {
        codes = { "A" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 4,
        mb = 30,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "library" },
        action = command("cannonmode"),
        auto_battle = { class = "at_once" },
    } :: Chip,
    ballmode = {
        codes = { "A" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 4,
        mb = 40,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "library" },
        action = command("ballmode"),
        auto_battle = { class = "at_once" },
    } :: Chip,
    swordmode = {
        codes = { "A" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 4,
        mb = 50,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "library" },
        action = command("swordmode"),
        auto_battle = { class = "at_once" },
    } :: Chip,
    fireplus = {
        codes = { "A" },
        element = "null",
        family = "null",
        class = "mega",
        rarity = 4,
        mb = 80,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "library" },
        real_op_free = true,
        dimming = power("fireplus", 0),
        auto_battle = { class = "into_reach", range = "ahead_then_column" },
    } :: Chip,
    thunderplus = {
        codes = { "A" },
        element = "null",
        family = "null",
        class = "mega",
        rarity = 4,
        mb = 80,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "library" },
        real_op_free = true,
        dimming = power("thunderplus", 2),
        auto_battle = { class = "into_reach", range = "ahead_then_column" },
    } :: Chip,
    aquapower = {
        codes = { "A" },
        element = "null",
        family = "null",
        class = "mega",
        rarity = 4,
        mb = 80,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "library" },
        real_op_free = true,
        dimming = power("aquapower", 1),
        auto_battle = { class = "into_reach", range = "ahead_then_column" },
    } :: Chip,
    woodpower = {
        codes = { "A" },
        element = "null",
        family = "null",
        class = "mega",
        rarity = 4,
        mb = 80,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "library" },
        real_op_free = true,
        dimming = power("woodpower", 3),
        auto_battle = { class = "into_reach", range = "ahead_then_column" },
    } :: Chip,
    blackweapon = {
        codes = { "A" },
        element = "null",
        family = "null",
        class = "mega",
        rarity = 4,
        mb = 64,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "library" },
        dimming = controller("blackweapon", animated("blackweapon", black_weapon, {
            layer_stepping = "while_dimmed",
        })),
        auto_battle = { class = "into_reach", range = "ahead_then_column" },
    } :: Chip,
    finalgun = {
        codes = { "A" },
        element = "null",
        family = "null",
        class = "giga",
        rarity = 4,
        mb = 80,
        damage = 50,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "library" },
        action = command("finalgun"),
        auto_battle = { class = "at_once" },
    } :: Chip,
    finalgunshot = {
        codes = {},
        element = "null",
        family = "summon",
        class = "special",
        rarity = 0,
        mb = 6,
        damage = 50,
        hit_param = 132,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        real_op_direct = true,
        dimming = controller("finalgunshot", animated("finalgunshot", barrage, {
            init_anim = 0x0A,
            skip_knightman_layer = true,
        })),
        auto_battle = { class = "at_once" },
    } :: Chip,
}
