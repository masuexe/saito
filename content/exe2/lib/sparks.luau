--!strict
-- EXE2's hit sparks (`collision:set_hit_effect`), verified against `Effect00` (`0x080BA1CC`, `0x0800120E`, `0x080A5B90`):
--   - `hit-spark` (`14-02`, 10 anims):
--       `0:6E` (`Eff00[0x03]` uncharged/plain), `1:11E` (`Eff00[0x06/0x2B]` heavy/guard tink),
--       `2:18E` (`Eff00[0x08]` fire), `3:14E` (`Eff00[0x09]` aqua), `4:13E` (`Eff00[0x07]` elec!),
--       `5:16E` (`Eff00[0x0A]` wood), `6:17E` (`Eff00[0x0B]` paralyze/stun), `7:24E` (`Eff00[0x0C]` trap `!`),
--       `8:5E` (`Eff00[0x0D]` break/shockwave/sword/hammer impact), `9:4E` (`Eff00[0x0E]`)
--   - `spreader-burst-fx` (`14-03`, 3 anims):
--       `0:12E` (`Eff00[0x04]` spreader/half-charge), `1:12E` (`Eff00[0x05]` 5x Charged Buster!), `2:7E` (`Eff00[0x33]`)
--   - `explosion` (`14-00`, 2 anims: `0:29E`, `1:8E`)
--   - `hit-marker` (`14-0a`, `0:18E` weakness / cut-in starburst)

local sparks = {}

local HIT_SPARK = asset.sprite("hit-spark")
local CHARGED_BURST = asset.sprite("spreader-burst-fx")
local EXPLOSION = asset.sprite("explosion")
local HIT_MARKER = asset.sprite("hit-marker")

-- Indexed by Saito element numbering (0=null, 1=fire, 2=aqua, 3=elec, 4=wood, 5=drain/charged).
local BY_ELEMENT: { [number]: Spark } = {
    [0] = new.spark { sprite = HIT_SPARK, anim = 0, palette = 0, steps = 6 },
    [1] = new.spark { sprite = HIT_SPARK, anim = 2, palette = 0, steps = 18 },
    [2] = new.spark { sprite = HIT_SPARK, anim = 3, palette = 0, steps = 14 },
    [3] = new.spark { sprite = HIT_SPARK, anim = 4, palette = 0, steps = 13 },
    [4] = new.spark { sprite = HIT_SPARK, anim = 5, palette = 0, steps = 16 },
    [5] = new.spark { sprite = CHARGED_BURST, anim = 1, palette = 0, steps = 12 },
}

sparks.plain = BY_ELEMENT[0]
sparks.charged = BY_ELEMENT[5]
sparks.fire, sparks.aqua, sparks.elec, sparks.wood = BY_ELEMENT[1], BY_ELEMENT[2], BY_ELEMENT[3], BY_ELEMENT[4]
sparks.heavy = new.spark { sprite = HIT_SPARK, anim = 1, palette = 0, steps = 11 }
sparks.guard = new.spark { sprite = HIT_SPARK, anim = 1, palette = 0, steps = 11 }
sparks.chip_destruction = new.spark { sprite = HIT_MARKER, anim = 0, palette = 0, steps = 18 }
sparks.breaking = new.spark { sprite = HIT_SPARK, anim = 8, palette = 0, steps = 5 }
sparks.shock = new.spark { sprite = HIT_SPARK, anim = 8, palette = 0, steps = 5 }
sparks.stun = new.spark { sprite = HIT_SPARK, anim = 6, palette = 0, steps = 17 }
sparks.blast = new.spark { sprite = EXPLOSION, anim = 0, palette = 0, steps = 29 }
sparks.cannon = new.spark { sprite = asset.sprite("cannon-spark"), anim = 0, palette = 0, steps = 26 }
sparks.prism = new.spark { sprite = asset.sprite("prism-spark"), anim = 0, palette = 0, steps = 16 }
sparks.poltrgst = new.spark { sprite = asset.sprite("cannon"), anim = 1, palette = 0, steps = 12 }

function sparks.of_element(element: number): Spark
    return BY_ELEMENT[element] or BY_ELEMENT[0]
end

return sparks
