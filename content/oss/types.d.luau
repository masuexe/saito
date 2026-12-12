-- Types shared across the oss pack's modules.

export type DimHook = (Object, DimmingChipSpec) -> Object?
export type SlideState = { direction: number, distance: number }
