--!strict
-- The two playable characters use the same card pool.

return {
    groups = {},
    choices = {
        {
            id = "character",
            navi = "megaman",
            fact = "character",
            presets = {
                { id = "exe", set = { character = "exe" } },
                { id = "star", set = { character = "star" } },
            },
        },
    },
    at_defaults = { "hp", "buster_attack", "buster_rapid", "buster_charge" },
    new = {
        -- A new folder can clear rocks with volleys, throw over them, take
        -- territory for swords, and repair cracks without needing a save.
        folder = {
            { chip = "cannon", code = "A" },
            { chip = "cannon", code = "B" },
            { chip = "cannon", code = "C" },
            { chip = "cannon", code = "D" },
            { chip = "cannon", code = "E" },
            { chip = "sword", code = "S" },
            { chip = "sword", code = "S" },
            { chip = "wideswrd", code = "S" },
            { chip = "wideswrd", code = "S" },
            { chip = "longswrd", code = "S" },
            { chip = "elecswrd", code = "S" },
            { chip = "aquatowr", code = "*" },
            { chip = "triarrow", code = "A" },
            { chip = "triarrow", code = "B" },
            { chip = "triarrow", code = "C" },
            { chip = "quake1", code = "Q" },
            { chip = "quake2", code = "Q" },
            { chip = "quake3", code = "Q" },
            { chip = "shotgun", code = "*" },
            { chip = "minibomb", code = "C" },
            { chip = "shokwave", code = "C" },
            { chip = "steal", code = "A" },
            { chip = "steal", code = "S" },
            { chip = "metguard", code = "A" },
            { chip = "invis2", code = "A" },
            { chip = "barrier", code = "*" },
            { chip = "repair", code = "S" },
            { chip = "recov80", code = "*" },
            { chip = "roll", code = "R" },
            { chip = "gutsman", code = "G" },
        },
    },
}
