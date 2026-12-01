-- Types shared across the exe2 pack's modules.

-- EXE2 Style Change types (packed in save byte 0x0DC1 as `(level << 6) | (style_type << 3) | element`).
export type StyleType = "normal" | "guts" | "custom" | "team" | "shield" | "hub"

-- EXE2 Style Change elements (0=null, 1=elec, 2=heat, 3=aqua, 4=wood).
export type StyleElement = "null" | "elec" | "heat" | "aqua" | "wood"
