--!strict
-- EXE1 hit sparks (`hit-spark` `00-8c`, 13 anims 0..12 verified in bn1.gba).

local SPARK = asset.sprite("hit-spark")

return {
    plain = new.spark { id = "plain", sprite = SPARK, anim = 0, palette = 0, steps = 12 },
    guard = new.spark { id = "guard", sprite = SPARK, anim = 1, palette = 0, steps = 12 },
    fire = new.spark { id = "fire", sprite = SPARK, anim = 2, palette = 0, steps = 12 },
    aqua = new.spark { id = "aqua", sprite = SPARK, anim = 3, palette = 0, steps = 12 },
    elec = new.spark { id = "elec", sprite = SPARK, anim = 4, palette = 0, steps = 12 },
    wood = new.spark { id = "wood", sprite = SPARK, anim = 5, palette = 0, steps = 12 },
    sword = new.spark { id = "sword", sprite = SPARK, anim = 6, palette = 0, steps = 12 },
}
