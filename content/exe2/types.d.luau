-- Types shared across the exe2 pack's modules.

-- EXE2 Style Change types (packed in save byte 0x0DC1 as `(level << 6) | (style_type << 3) | element`).
export type StyleType = "normal" | "guts" | "custom" | "team" | "shield" | "hub"

-- EXE2 Style Change elements (0=null, 1=elec, 2=heat, 3=aqua, 4=wood).
export type StyleElement = "null" | "elec" | "heat" | "aqua" | "wood"

-- Shared Poltrgst obstacle lift/throw state mixed in by `lib/poltrgst.luau`.
export type PoltrgstState = {
    pg_phase: number,
    pg_timer: number,
    pg_orig_side: number,
    pg_tx: number,
    pg_ty: number,
    pg_ox: number,
    pg_oz: number,
    pg_vx: number,
    pg_vy: number,
    pg_vz: number,
}
