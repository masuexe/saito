--!strict
local looks = require("@exelib/looks")

-- =============================================================================
-- Paired EffectObj Synced Overlay Helper (`Eff[0x26]`, `Eff[0x2B]`, `Eff[0x0B]`, `Eff[0x1E]`)
-- =============================================================================
export type SyncOverlayOpts = {
    dx: number?,
    dy: number?,
    dz: number?,
    flip: number?,
    fixed_anim: number?,
    palette: number?,
    sync_palette: boolean?,
    alpha_only: boolean?,
    shadow: ("with_sprite" | "ground" | "hidden")?,
    under_objects: boolean?,
}

type SyncOverlayState = {
    anim_offset: number,
    fixed_anim: number,
    use_fixed_anim: boolean,
    dx: number,
    dy: number,
    dz: number,
    override_flip: number,
    has_override_flip: boolean,
    sync_palette: boolean,
    alpha_only: boolean,
}

local function sync_overlay_step(me: Object)
    local parent = me.related1
    if parent == nil or not parent.active then
        me.visible = false
        me:free()
        return
    end
    local s = me.state :: SyncOverlayState
    local pp = parent.pos
    me.pos = Vec3.new(int.i32(pp.x + s.dx), int.i32(pp.y + s.dy), int.i32(pp.z + s.dz))
    me.visible = parent.visible
    if s.has_override_flip then
        me.sprite:set_flip(s.override_flip)
    else
        looks.copy(me.sprite, parent.sprite, "hflip")
    end
    if s.sync_palette then
        looks.copy(me.sprite, parent.sprite, "palette")
    end
    me.sprite.alpha = parent.sprite.alpha
    if not s.alpha_only then
        me.sprite.white = parent.sprite.white
        me.sprite.color_shader = parent.sprite.color_shader
    end
    local target_anim = if s.use_fixed_anim then s.fixed_anim else (parent.anim + s.anim_offset)
    if target_anim ~= me.anim then
        me.anim = target_anim
        me.anim_loaded = 0xFF
    end
    if me.visible then
        me:update_sprite_while_dimmed()
    end
end

local SYNCED_OVERLAY_KIND = new.kind {
    id = "navis/synced-overlay",
    pool = "effect",
    state = {
        anim_offset = "i16",
        fixed_anim = "i16",
        use_fixed_anim = "bool",
        dx = "i32",
        dy = "i32",
        dz = "i32",
        override_flip = "u8",
        has_override_flip = "bool",
        sync_palette = "bool",
        alpha_only = "bool",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me:set_lifecycle("update")
            sync_overlay_step(me)
        elseif l == "update" then
            sync_overlay_step(me)
        else
            me:free()
        end
    end,
}

local function spawn_synced_overlay(
    parent: Object,
    sprite: SpriteAsset,
    anim_offset: number,
    opts: SyncOverlayOpts?
): Object?
    local o = battle.spawn(SYNCED_OVERLAY_KIND, parent.pos)
    if not o then
        return nil
    end
    local cfg: SyncOverlayOpts = opts or {}
    local sp = o.sprite
    sp:load(sprite)
    sp.shadow = cfg.shadow or "with_sprite"
    sp.under_objects = cfg.under_objects == true
    if cfg.palette ~= nil then
        sp.palette = cfg.palette
    end
    o.alliance = parent.alliance
    o.related1 = parent
    o.run_while_dimmed = true
    local s = o.state :: SyncOverlayState
    s.anim_offset = anim_offset
    s.use_fixed_anim = cfg.fixed_anim ~= nil
    s.fixed_anim = cfg.fixed_anim or 0
    s.dx = cfg.dx or 0
    s.dy = cfg.dy or 0
    s.dz = cfg.dz or 0
    s.has_override_flip = cfg.flip ~= nil
    s.override_flip = cfg.flip or 0
    s.sync_palette = cfg.sync_palette == true
    s.alpha_only = cfg.alpha_only == true
    if s.has_override_flip then
        sp:set_flip(s.override_flip)
    else
        looks.copy(sp, parent.sprite, "hflip")
    end
    local init_anim = if s.use_fixed_anim then s.fixed_anim else (parent.anim + anim_offset)
    o.anim, o.anim_loaded = init_anim, 0xFF
    return o
end

return spawn_synced_overlay
