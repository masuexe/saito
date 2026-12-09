--!strict
-- EXE1 panel types: ONLY `normal`, `cracked`, and `broken` exist in AREE/AREJ (`PanelFlags` 0x08006B8C).
-- Broken/cracked panels mend after 900 frames (0x384 = 15.0s).

local panels = require("@exelib/panels")

return {
    types = {
        normal = { flags = 0x00010010 },
        cracked = { flags = 0x00010050 },
        broken = { flags = 0x00014000 },
    },
    numbers = {
        "normal",
        "cracked",
        "broken",
    },
    roles = { missing = "broken", broken = "broken", cracked = "cracked", normal = "normal" },
    start_visible = {
        { true, true, true, true, true, true, true, true },
        { true, true, true, true, true, true, true, true },
        { true, true, true, true, true, true, true, true },
        { true, true, true, true, true, true, true, true },
        { true, true, true, true, true, true, true, true },
    },
    front_edges = {
        { false, false, false, false, false, false, false, false },
        { false, false, false, false, false, false, false, false },
        { false, false, false, false, false, false, false, false },
        { false, false, false, false, false, false, false, false },
        { false, false, false, false, false, false, false, false },
    },
    step = {
        grounded = {
            { require = 0x00000010, forbid = 0x3b8800a0 },
            { require = 0x00000030, forbid = 0x37880080 },
        },
        floor_free = {
            { require = 0x00000000, forbid = 0x3b8800a0 },
            { require = 0x00000020, forbid = 0x37880080 },
        },
    },
    dash_step = {
        grounded = {
            { require = 0x00000010, forbid = 0x3f8800a0 },
            { require = 0x00000030, forbid = 0x3f880080 },
        },
        floor_free = {
            { require = 0x00000000, forbid = 0x3f8800a0 },
            { require = 0x00000020, forbid = 0x3f880080 },
        },
    },
    any_side_step = {
        grounded = {
            { require = 0x00000010, forbid = 0x07800000 },
            { require = 0x00000010, forbid = 0x0B800000 },
        },
        floor_free = {
            { require = 0x00000000, forbid = 0x07800000 },
            { require = 0x00000000, forbid = 0x0B800000 },
        },
    },
    mend = { normal = 900, battle_mode_1 = 900 },
    reservations = "unmarked",
    type_mask = 0x00023F5F,
    occupied_mask = panels.OCCUPIED,
    drawn = "own_tables",
}
