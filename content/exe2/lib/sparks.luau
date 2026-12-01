--!strict
-- EXE2's hit sparks (`collision:set_hit_effect`), using sprites in `compat/assets.toml`:
--   - `hit-spark` (`1c-00`, 2 anims: `0:28L, 1:43E`, 2 palettes `0..1`)
--   - `explosion` (`14-00`, 2 anims: `0:29E, 1:8E`, 44 palettes)
--   - `small-puff` (`14-01`, 2 anims: `0:16E, 1:16E`, 38 palettes)
--   - `guard-tink` (`1c-24`, 3 anims: `0..2:46L`, 6 palettes)
--   - `exclamation` (`1c-26`, 4 anims: `0..3:2E`, 2 palettes)
--   - `paralyze-fx` (`1c-11`, 8 anims: `0..7:6E`)

local sparks = {}

local HIT_SPARK = asset.sprite("hit-spark")
local EXPLOSION = asset.sprite("explosion")
local SMALL_PUFF = asset.sprite("small-puff")
local GUARD_TINK = asset.sprite("guard-tink")
local EXCLAMATION = asset.sprite("exclamation")
local PARALYZE_FX = asset.sprite("paralyze-fx")

-- Indexed by Saito element numbering (0=null, 1=fire, 2=aqua, 3=elec, 4=wood, 5=drain/charged).
local BY_ELEMENT: { [number]: Spark } = {
    [0] = new.spark { sprite = HIT_SPARK, anim = 0, palette = 0, steps = 8 },
    [1] = new.spark { sprite = EXPLOSION, anim = 1, palette = 0, steps = 8 },
    [2] = new.spark { sprite = SMALL_PUFF, anim = 1, palette = 0, steps = 14 },
    [3] = new.spark { sprite = PARALYZE_FX, anim = 0, palette = 0, steps = 6 },
    [4] = new.spark { sprite = HIT_SPARK, anim = 0, palette = 1, steps = 12 },
    [5] = new.spark { sprite = HIT_SPARK, anim = 1, palette = 0, steps = 12 },
}

sparks.plain = BY_ELEMENT[0]
sparks.charged = BY_ELEMENT[5]
sparks.fire, sparks.aqua, sparks.elec, sparks.wood = BY_ELEMENT[1], BY_ELEMENT[2], BY_ELEMENT[3], BY_ELEMENT[4]
sparks.heavy = new.spark { sprite = EXPLOSION, anim = 1, palette = 0, steps = 8 }
sparks.impact = new.spark { sprite = EXPLOSION, anim = 0, palette = 0, steps = 29 }
sparks.guard = new.spark { sprite = GUARD_TINK, anim = 0, palette = 0, steps = 10 }
sparks.chip_destruction = new.spark { sprite = EXCLAMATION, anim = 0, palette = 0, steps = 12 }
sparks.breaking = new.spark { sprite = HIT_SPARK, anim = 1, palette = 0, steps = 12 }
sparks.roll = new.spark { sprite = HIT_SPARK, anim = 0, palette = 1, steps = 8 }
sparks.shock = new.spark { sprite = HIT_SPARK, anim = 0, palette = 0, steps = 6 }
sparks.blast = new.spark { sprite = EXPLOSION, anim = 0, palette = 0, steps = 29 }

function sparks.of_element(element: number): Spark
    return BY_ELEMENT[element] or BY_ELEMENT[0]
end

return sparks
