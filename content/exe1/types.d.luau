-- Types shared across the exe1 pack's modules.

-- EXE1 MegaMan Armor types (`gPlayerState +0x17`: 0=normal, 2=heat, 3=aqua, 4=wood).
export type ArmorType = "normal" | "heat" | "aqua" | "wood"

export type DimHook = (Object, DimmingChipSpec) -> Object?
export type SlideState = { direction: number, distance: number }
