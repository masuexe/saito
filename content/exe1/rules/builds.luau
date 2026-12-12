--!strict
-- EXE1 builds: single-version game (`groups = {}`), MegaMan Armor choices (`normal`, `heat`, `aqua`, `wood`),
-- and a legal 30-chip vertical-slice folder (no `*` codes, no Regular chip, <=10 standard, <=5 Navi total).

return {
    groups = {},
    choices = {
        {
            id = "armor",
            navi = "megaman",
            fact = "armor",
            presets = {
                { id = "normal", set = { armor = "normal" } },
                { id = "heat", set = { armor = "heat" } },
                { id = "aqua", set = { armor = "aqua" } },
                { id = "wood", set = { armor = "wood" } },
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
            { chip = "aquatowr", code = "A" },
            { chip = "triarrow", code = "A" },
            { chip = "triarrow", code = "B" },
            { chip = "triarrow", code = "C" },
            { chip = "quake1", code = "Q" },
            { chip = "quake2", code = "Q" },
            { chip = "quake3", code = "Q" },
            { chip = "shotgun", code = "Q" },
            { chip = "minibomb", code = "C" },
            { chip = "shokwave", code = "C" },
            { chip = "steal", code = "A" },
            { chip = "steal", code = "S" },
            { chip = "metguard", code = "A" },
            { chip = "invis2", code = "A" },
            { chip = "barrier", code = "S" },
            { chip = "repair", code = "S" },
            { chip = "recov80", code = "A" },
            { chip = "roll", code = "R" },
            { chip = "gutsman", code = "G" },
        },
    },
}
