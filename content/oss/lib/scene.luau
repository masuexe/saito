--!strict
-- Shared Dim_HideMegaMan / Dim_RestoreMegaMan timing. Frame zero in
-- tick() is the summoned actor's first tick, after the banner and fade.
local dim = require("@exelib/dimming")
local strike = require("./strike")
local APPEAR = asset.sound("navi-appear")
local RESTORE = asset.sound("appear")
local EXE_BODY = asset.sprite("megaman")
local SS_BODY = asset.sprite("ssrockman")
local scene = {}

type Actor = {
    id: string,
    sprite: SpriteAsset,
    duration: number,
    tick: (Object, Object, number, number) -> (),
    wait: number?,
    hold: number?,
    silent_entry: boolean?,
    silent_exit: boolean?,
    player: boolean?,
    follow_form: boolean?,
    palette: number?,
    keep_user: boolean?,
}

function scene.actor(spec: Actor): Kind
    local wait, hold = spec.wait or 30, spec.hold or 0
    return new.kind {
        id = spec.id,
        pool = "effect",
        state = { tier = "u8", finish = "u16", tx = "u8", ty = "u8", count = "u8", hits = "u32" },
        update = dim.phases {
            name = spec.id,
            effect = function(me: Object)
                local user = me.related1
                if not user or not user.active then
                    me.visible = false
                    dim.done(me)
                    return
                end
                if me.phase_init == 0 then
                    if not spec.keep_user then
                        dimming.hide_user(user)
                    end
                    me.timer = 0
                    me.state.finish = spec.duration
                    me.phase_init = 4
                end
                local t = me.timer - wait
                if t == 0 then
                    me:set_coordinates_from_panel()
                    if spec.follow_form then
                        -- B6XJ OV0 0x0206F3C0 (`GetPlayerSpriteId`): swap EXE vs SS MegaMan by active form.
                        local is_exe = battle.navi(me.alliance).form.base
                        me.sprite:load(if is_exe then EXE_BODY else SS_BODY)
                        me.sprite.palette = if is_exe then me.alliance * 4 else 0
                        me.sprite:set_flip(me.alliance)
                    elseif spec.player then
                        me.sprite:load(spec.sprite)
                        me.sprite.palette = if spec.palette ~= nil then spec.palette else me.alliance * 4
                        me.sprite:set_flip(me.alliance)
                    else
                        me.sprite:load(spec.sprite)
                        me.sprite:set_flip(1 - me.alliance)
                    end
                    me.sprite.shadow = "ground"
                    me.visible = true
                    if not spec.silent_entry then
                        battle.play_sound(APPEAR)
                    end
                end
                if t >= 0 and t < me.state.finish then
                    spec.tick(me, user, t, me.state.tier)
                    if me.visible then
                        me.sprite:step()
                    end
                elseif t >= me.state.finish then
                    me.visible = false
                    if t >= me.state.finish + hold then
                        if not spec.keep_user then
                            dimming.show_user(user)
                        end
                        if not spec.silent_exit then
                            battle.play_sound(RESTORE)
                        end
                        dim.done(me)
                        return
                    end
                end
                me.timer += 1
            end,
        },
    }
end

function scene.hook(kind: Kind, tier: number): DimHook
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dim.spawn(kind, user, spec, true)
        if o then
            o.state.tier = tier
        end
        return o
    end
end

function scene.series(id: string, actor: Kind, code: string, elem: string, powers: { number }, rare: boolean?): { [string]: ChipSpec }
    local out: { [string]: ChipSpec } = {}
    for tier, power in powers do
        local key = if tier == 1 then id else id .. tier
        out[key] = {
            codes = { code }, element = elem, family = "summon", class = "mega",
            rarity = if rare then 4 else tier + 1, damage = power, lockout = 16,
            flags = if power > 0 then { "dimming", "has_damage", "navi" } else { "dimming", "navi" },
            navi = scene.hook(actor, tier),
        }
    end
    return out
end

function scene.place(me: Object, x: number, y: number)
    me.panel_x, me.panel_y = x, y
    me:set_coordinates_from_panel()
end

function scene.enemy_at(me: Object, x: number, y: number): boolean
    return field.valid(x, y) and bit32.btest(field.flags(x, y), if me.alliance == 0 then 0x0400_0000 else 0x0800_0000)
end

-- OSS dimming panel masks (0x000008A0 / 0x00000850): opposing actor or obstacle (0x0080_0000).
function scene.target_at(me: Object, x: number, y: number): boolean
    return field.valid(x, y) and bit32.btest(field.flags(x, y), if me.alliance == 0 then 0x0480_0000 else 0x0880_0000)
end

-- OV0 0x0205F894 scans all rows strictly ahead for opponents and
-- obstacles. Storm, both Double Heroes and Double Rockman share it.
function scene.hit_ahead(me: Object)
    for x = me.panel_x + me.facing, if me.facing > 0 then 6 else 1, me.facing do
        for y = 3, 1, -1 do
            if scene.target_at(me, x, y) then
                strike.panel(me, x, y, me.damage, 0, 2)
            end
        end
    end
end

function scene.height(me: Object, z: number)
    me.pos = Vec3.new(me.pos.x, me.pos.y, math.max(z, 0))
end

function scene.spawn(kind: Kind, parent: Object, x: number, y: number): Object?
    local o = battle.spawn(kind, parent.pos)
    if o then
        o.alliance, o.flip = parent.alliance, parent.flip
        scene.place(o, x, y)
        o:set_damage_word(parent.damage)
        o.run_while_dimmed = true
    end
    return o
end

-- +1 px ground Y and +1 px Z preserves screen (x, y - z) while strictly
-- sorting in front of the summoned actor (which also lives in pool "effect")
-- under slot-order tie-breaking.
function scene.fx(me: Object, fx: Effect, x: number, y: number, z: number?, flip: number?): Object?
    local cx, cy = field.center(x, y)
    local o = battle.effect(Vec3.new(cx, cy + 0x1_0000, (z or 0) + 0x1_0000), fx, if flip ~= nil then flip else me.alliance)
    if o then
        o.run_while_dimmed = true
    end
    return o
end

return scene
