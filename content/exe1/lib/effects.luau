--!strict
-- EXE1 shared one-shot battle effects.

local DELETION = asset.sprite("deletion")
local HEAL = asset.sprite("heal")
local PUFF = asset.sprite("small-puff")
local EXPLOSION = asset.sprite("explosion")
local WIDE_SLASH = asset.sprite("wide-slash")
local CANNON = asset.sprite("cannon")
local MAX_MODE = asset.sprite("max-mode")

return {
    deletion = new.effect { id = "deletion", sprite = DELETION, anim = 0, palette = 0, steps = 17 },
    heal = new.effect { id = "heal", sprite = HEAL, anim = 0, palette = 0, steps = 12 },
    small_puff = new.effect { id = "small-puff", sprite = PUFF, anim = 0, palette = 0, steps = 12 },
    cut_in_flash = new.effect { id = "cut-in-flash", sprite = asset.sprite("cut-in-flash"), anim = 0, palette = 0, steps = 30 },
    trap_mark = new.effect { id = "trap-mark", sprite = PUFF, anim = 1, palette = 0, steps = 16 },
    burst = new.effect { id = "burst", sprite = EXPLOSION, anim = 0, palette = 0, steps = 16 },
    muzzle_flash = new.effect { id = "muzzle-flash", sprite = CANNON, anim = 1, palette = 0, steps = 28 },
    wide_slash = new.effect { id = "wide-slash", sprite = WIDE_SLASH, anim = 0, palette = 0, steps = 10 },
    max_mode = new.effect { id = "max-mode", sprite = MAX_MODE, anim = 0, palette = 0, steps = 12 },
}
