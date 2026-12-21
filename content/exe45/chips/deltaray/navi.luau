--!strict
-- BR4J 0808BBD8 selects phase 1C and 0808BEB0 allows automatic follow-ups.

local attachment = require("../../objects/attachment")
local collision = require("../../rules/collision")
local common = require("@exelib/deltaray/navi")
local navi_chips = require("../../lib/navi_chips")
local deletion_sprite = asset.sprite("deletion")
local follow_effect_sprite = asset.sprite("follow-effect")
local hit_sparks_sprite = asset.sprite("hit-sparks")
local protoman_sprite = asset.sprite("protoman")
local sword_slash_sprite = asset.sprite("sword-slash")
local sword_sprite = asset.sprite("sword")

-- 0x080CD6E0, as his strike asks (attachment row 3, his sword's animation, animating while dimmed).
local function attach(owner: Object, look: AttachmentLook, which: Slot, options: AttachmentOptions?): Object?
    local anim = if options then options.anim or 0 else 0
    local while_dimmed = options ~= nil and options.while_dimmed == true
    return attachment.attach(owner, look, which, anim, while_dimmed)
end

local deltaray = common.make {
    id = "deltaray/navi",
    sprite = protoman_sprite,
    sounds = {
        appear = asset.sound("appear"),
        arrive = asset.sound("log-in"),
        mark = asset.sound("mark"),
        swing = asset.sound("sword-swing"),
        burst = asset.sound("delta-ray-burst"),
    },
    -- Effect rows 3, 0x60 and 0x5E.
    flash = new.effect { sprite = deletion_sprite, anim = 0, palette = 0, steps = 22 },
    mark = new.effect { sprite = hit_sparks_sprite, anim = 11, palette = 1, steps = 20 },
    slash = new.effect { sprite = sword_slash_sprite, anim = 0, palette = 0, steps = 15 },
    attach = attach,
    sword = attachment.look { sprite = sword_sprite, palette = 0 },
    sword_anim = 7,
    self_type = collision.slash,
    target = collision.hits_navis,
    finish_anim = 15,
    -- His bursts (the follow effect's look 4, 0x080E58B4, which isn't shown as he is).
    burst = { id = "deltaray/burst", sprite = follow_effect_sprite, copies_visibility = false },
    flashes = false,
    candidate_x = common.behind,
    tracks = false,
    operation_target = function(side: number): Object?
        local _, target = battle.real_op_tactics(side)
        return target or battle.player(1 - side)
    end,
    summoned_alone = true,
    first_column = function(me: Object): number
        return if me.alliance == 0 then 2 else 5
    end,
    strike_at_once = true,
}

-- What the DeltaRay chip states for its controller: the controller's id (the original's effect object #0x42,
-- 0x080E6A18, for all six navis' chips: compat maps each to it) and his palette (0x0800B950 by the chip's level, 0:
-- ProtoMan's two palettes a variant).
export type ChipSpec = { id: string, palette: number }

-- The DeltaRay chip's controller: the user warps out, DeltaRay, the user warps back in.
local function controller(chip: ChipSpec): NaviChipController
    local summon = deltaray.summon { palette = chip.palette }
    -- 0x080C76CE: DeltaRay for the controller's user, with the damage plus the bonus.
    local function spawn(c: Object, user: Object, damage: number): Object?
        return summon(user, c, { panel_x = c.panel_x, panel_y = c.panel_y, element = c.element, damage = damage })
    end
    return navi_chips.controller { id = chip.id, name = "DeltaRay", spawn = spawn, steps = navi_chips.SHARED }
end

return { controller = controller }
