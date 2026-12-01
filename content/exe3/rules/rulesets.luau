--!strict
-- EXE3's rulesets:
-- 1. `unrestricted`: Single-version (White or Blue, including Ground/Shadow Style and version Gigas);
--    all legally obtainable chips (including Punk, BassGS, V5 Navis) and EX codes allowed.
-- 2. `foldrbak_once`: Same build rules as `unrestricted`, with FoldrBak limited to 1 successful use per battle
--    (kept in the restored folder, subsequent uses fizzle).
-- 3. `official`: Capcom Net Battle Tour 2003 official rules — single-version, FoldrBak once per battle,
--    and at most 1 Program Advance activation total per battle (NavRcycl does not count).
-- 4. `jp`: Japanese competitive rules — single-version, FoldrBak once per battle, each distinct PA once per battle
--    (NavRcycl does not count), Rook banned, HubBatc + BugStop mutually exclusive, max 1 chip per V1–V5 Navi family
--    (Bass Giga chips unrestricted), and Standard chip MB-tier copy limits (0–29MB: 4, 30–39MB: 3, 40–49MB: 2, 50MB+: 1).

local JP_NAVI_FAMILIES = {
    { "roll", "rollv2", "rollv3" },
    { "gutsman", "gutsmanv2", "gutsmanv3", "gutsmanv4", "gutsmanv5" },
    { "protoman", "protomnv2", "protomnv3", "protomnv4", "protomnv5" },
    { "flashman", "flashmnv2", "flashmnv3", "flashmnv4", "flashmnv5" },
    { "beastman", "beastmnv2", "beastmnv3", "beastmnv4", "beastmnv5" },
    { "bubblman", "bubblmnv2", "bubblmnv3", "bubblmnv4", "bubblmnv5" },
    { "desrtman", "desrtmnv2", "desrtmnv3", "desrtmnv4", "desrtmnv5" },
    { "plantman", "plantmnv2", "plantmnv3", "plantmnv4", "plantmnv5" },
    { "flamman", "flammanv2", "flammanv3", "flammanv4", "flammanv5" },
    { "drillman", "drillmnv2", "drillmnv3", "drillmnv4", "drillmnv5" },
    { "metalman", "metalmnv2", "metalmnv3", "metalmnv4", "metalmnv5" },
    { "kingman", "kingmanv2", "kingmanv3", "kingmanv4", "kingmanv5" },
    { "mistman", "mistmanv2", "mistmanv3", "mistmanv4", "mistmanv5" },
    { "bowlman", "bowlmanv2", "bowlmanv3", "bowlmanv4", "bowlmanv5" },
    { "darkman", "darkmanv2", "darkmanv3", "darkmanv4", "darkmanv5" },
    { "japanman", "japanmnv2", "japanmnv3", "japanmnv4", "japanmnv5" },
}

return {
    categories = {
        { fact = "folder" },
        { fact = "navicust_programs" },
        { fact = "navicust_ex_code" },
    },
    presets = {
        { id = "unrestricted", versions = "one_per_build" },
        { id = "foldrbak_once", versions = "one_per_build", foldrbak_once = true },
        { id = "official", versions = "one_per_build", foldrbak_once = true, pa_limit = "once_total" },
        {
            id = "jp",
            versions = "one_per_build",
            foldrbak_once = true,
            pa_limit = "once_each",
            ban = {
                folder = { "rook" },
            },
            limits = {
                mb_tier_copies = { false, false, 3, 2, 1 },
            },
            exclusive = {
                navicust_programs = {
                    { "hubbatc", "bugstop" },
                },
                folder = JP_NAVI_FAMILIES,
            },
        },
    },
}
