--!strict
-- EXE2's builds: single-version game (`groups = {}`), Style Change choices (including HubStyle),
-- competitive defaults, and the exact 30-chip New Game starter folder (`AE2E` `0x08009974` / `AE2J` `0x08009834`).

return {
    groups = {},
    choices = {
        {
            id = "style_type",
            navi = "megaman",
            fact = "style_type",
            presets = {
                { id = "normal", set = { style_type = "normal" } },
                { id = "guts", set = { style_type = "guts" } },
                { id = "custom", set = { style_type = "custom" } },
                { id = "team", set = { style_type = "team" } },
                { id = "shield", set = { style_type = "shield" } },
                { id = "hub", set = { style_type = "hub" } },
            },
        },
        {
            id = "style_element",
            navi = "megaman",
            fact = "style_element",
            unless = { fact = "style_type", values = { "normal", "hub" } },
            presets = {
                { id = "elec", set = { style_element = "elec" } },
                { id = "heat", set = { style_element = "heat" } },
                { id = "aqua", set = { style_element = "aqua" } },
                { id = "wood", set = { style_element = "wood" } },
            },
        },
    },
    at_defaults = { "hp", "reg_up", "buster_attack", "buster_rapid", "buster_charge", "style_level" },
    -- Exact 30-chip New Game starter folder (`AE2E` `0x08009974`):
    -- 3x cannon A, 2x cannon B, 3x shotgun J, 3x v-gun L, 3x minibomb B,
    -- 2x recov10 A, 3x recov10 L, 1x escape F, 4x sword S, 1x wideswrd L,
    -- 2x panlout1 B, 2x atk-10 *, 1x areagrab S.
    new = {
        folder = {
            { chip = "cannon", code = "A" },
            { chip = "cannon", code = "A" },
            { chip = "cannon", code = "A" },
            { chip = "cannon", code = "B" },
            { chip = "cannon", code = "B" },
            { chip = "shotgun", code = "J" },
            { chip = "shotgun", code = "J" },
            { chip = "shotgun", code = "J" },
            { chip = "v-gun", code = "L" },
            { chip = "v-gun", code = "L" },
            { chip = "v-gun", code = "L" },
            { chip = "minibomb", code = "B" },
            { chip = "minibomb", code = "B" },
            { chip = "minibomb", code = "B" },
            { chip = "recov10", code = "A" },
            { chip = "recov10", code = "A" },
            { chip = "recov10", code = "L" },
            { chip = "recov10", code = "L" },
            { chip = "recov10", code = "L" },
            { chip = "escape", code = "F" },
            { chip = "sword", code = "S" },
            { chip = "sword", code = "S" },
            { chip = "sword", code = "S" },
            { chip = "sword", code = "S" },
            { chip = "wideswrd", code = "L" },
            { chip = "panlout1", code = "B" },
            { chip = "panlout1", code = "B" },
            { chip = "atk-10", code = "*" },
            { chip = "atk-10", code = "*" },
            { chip = "areagrab", code = "S" },
        },
    },
}
