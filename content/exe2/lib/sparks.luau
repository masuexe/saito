--!strict
-- EXE2's hit sparks (`collision:set_hit_effect`), verified against `Effect00` (`0x080BA1CC` & `0x08001218`):
--   - `hit-spark` (`14-02`, 10 anims: `0:6E` plain, `1:11E` guard tink, `2:18E` fire, `3:14E` aqua,
--     `4:13E` charged, `5:16E` wood, `6:17E`, `7:24E` trap `!` mark, `8:5E`, `9:4E`)
--   - `explosion` (`14-00`, 2 anims: `0:29E`, `1:8E`)
--   - `small-puff` (`14-01`, 2 anims: `0:16E`, `1:16E`)
--   - `exclamation` (`1c-26`, 4 anims: `0..3:2E`)
--   - `paralyze-fx` (`1c-11`, 8 anims: `0..7:6E`)

local sparks = {}

local HIT_SPARK = asset.sprite("hit-spark")
local EXPLOSION = asset.sprite("explosion")
local SMALL_PUFF = asset.sprite("small-puff")
local EXCLAMATION = asset.sprite("exclamation")
local PARALYZE_FX = asset.sprite("paralyze-fx")

-- Indexed by Saito element numbering (0=null, 1=fire, 2=aqua, 3=elec, 4=wood, 5=drain/charged).
local BY_ELEMENT: { [number]: Spark } = {
    [0] = new.spark { sprite = HIT_SPARK, anim = 0, palette = 0, steps = 6 },
    [1] = new.spark { sprite = HIT_SPARK, anim = 2, palette = 0, steps = 18 },
    [2] = new.spark { sprite = HIT_SPARK, anim = 3, palette = 0, steps = 14 },
    [3] = new.spark { sprite = PARALYZE_FX, anim = 0, palette = 0, steps = 6 },
    [4] = new.spark { sprite = HIT_SPARK, anim = 5, palette = 0, steps = 16 },
    [5] = new.spark { sprite = HIT_SPARK, anim = 4, palette = 0, steps = 13 },
}

sparks.plain = BY_ELEMENT[0]
sparks.charged = BY_ELEMENT[5]
sparks.fire, sparks.aqua, sparks.elec, sparks.wood = BY_ELEMENT[1], BY_ELEMENT[2], BY_ELEMENT[3], BY_ELEMENT[4]
sparks.heavy = new.spark { sprite = EXPLOSION, anim = 1, palette = 0, steps = 8 }
sparks.impact = new.spark { sprite = EXPLOSION, anim = 0, palette = 0, steps = 29 }
sparks.guard = new.spark { sprite = HIT_SPARK, anim = 1, palette = 0, steps = 11 }
sparks.chip_destruction = new.spark { sprite = EXCLAMATION, anim = 0, palette = 0, steps = 12 }
sparks.breaking = new.spark { sprite = HIT_SPARK, anim = 4, palette = 0, steps = 13 }
sparks.roll = new.spark { sprite = HIT_SPARK, anim = 0, palette = 0, steps = 6 }
sparks.shock = new.spark { sprite = HIT_SPARK, anim = 0, palette = 0, steps = 6 }
sparks.blast = new.spark { sprite = EXPLOSION, anim = 0, palette = 0, steps = 29 }
sparks.cannon = new.spark { sprite = asset.sprite("cannon-spark"), anim = 0, palette = 0, steps = 16 }

function sparks.of_element(element: number): Spark
    return BY_ELEMENT[element] or BY_ELEMENT[0]
end

return sparks
