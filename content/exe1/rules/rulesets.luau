--!strict
-- EXE1 rulesets: GBA NetBattle and community presets.

return {
    categories = {
        { fact = "folder" },
    },
    presets = {
        { id = "unrestricted", versions = "mixed" },
        {
            id = "jp",
            versions = "mixed",
            limits = {
                standard_copies = 5,
                single_copy = { "interupt", "anubis" },
                require_default = { "armor" },
            },
        },
        { id = "cn", versions = "mixed", limits = { standard_copies = 5 } },
    },
}
