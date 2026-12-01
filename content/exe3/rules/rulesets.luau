--!strict
-- EXE3's rulesets: EXE3 has no Patch Cards (Masters/Senior classes were introduced with e-Reader cards in EXE4),
-- so the single built-in preset is Unrestricted (`unrestricted`, mixed White/Blue). Players can still create custom
-- rulesets regulating chips, NaviCust programs, and ModTools EX codes.

return {
    categories = {
        { fact = "folder" },
        { fact = "navicust_programs" },
        { fact = "navicust_ex_code" },
    },
    presets = {
        { id = "unrestricted", versions = "mixed" },
    },
}
