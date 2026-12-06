--!strict
-- EXE2's competitive and link-cable rulesets:
--   1. `unrestricted`: Unrestricted GBA Link Cable Rules (default).
--   2. `legacy_collection`: Mega Man Battle Network Legacy Collection Vol. 1 Online Rules (at most 1 Gospel chip).
--   3. `official`: Capcom Official 2002 Tournament Rules (max 1 copy per Navi/Gospel chip, max 5 `*` chips).

return {
    categories = {
        { fact = "folder" },
    },
    presets = {
        { id = "unrestricted", versions = "mixed" },
        { id = "legacy_collection", versions = "mixed", limits = { giga_copies = 1, giga_total = 1 } },
        { id = "official", versions = "mixed", limits = { mega_copies = 1, giga_copies = 1, star_total = 5 } },
    },
}
