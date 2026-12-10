--!strict
-- EXE1 hit sparks (`AREE` `Fx00_Table` `0x0807B4E4` verified sprite IDs).

return {
    plain = new.spark { id = "plain", sprite = asset.sprite("hit-spark"), anim = 0, palette = 0, steps = 6 },
    guard = new.spark { id = "guard", sprite = asset.sprite("guard-spark"), anim = 0, palette = 0, steps = 12 },
    fire = new.spark { id = "fire", sprite = asset.sprite("fire-spark"), anim = 0, palette = 0, steps = 12 },
    aqua = new.spark { id = "aqua", sprite = asset.sprite("aqua-spark"), anim = 0, palette = 0, steps = 12 },
    elec = new.spark { id = "elec", sprite = asset.sprite("elec-spark"), anim = 0, palette = 0, steps = 12 },
    wood = new.spark { id = "wood", sprite = asset.sprite("wood-spark"), anim = 0, palette = 0, steps = 12 },
    sword = new.spark { id = "sword", sprite = asset.sprite("sword-spark"), anim = 0, palette = 0, steps = 12 },
    -- AREE `Fx00_Table[7]` (`Spr 0xD9 anim 0`, 12f) = 8x half-charge; `Fx00_Table[8]` (`Spr 0xD9 anim 1`, 12f) = 16x full-charge.
    charge = new.spark { id = "charge", sprite = asset.sprite("charge-spark"), anim = 0, palette = 0, steps = 12 },
    charge_full = new.spark { id = "charge-full", sprite = asset.sprite("charge-spark"), anim = 1, palette = 0, steps = 12 },
    cannon = new.spark { id = "cannon", sprite = asset.sprite("cannon-spark"), anim = 0, palette = 0, steps = 16 },
}
