--!strict
-- EXE4.5 builds: single-version game (`groups = {}`), starting with RockMan's
-- original BR4J starter folder (0x0801A818, 30 chips all code "A").

return {
    groups = {},
    choices = {
        {
            id = "action_r",
            navi = "megaman",
            fact = "action_r",
            swap_with = "action_l",
            presets = {
                { id = "buster", set = { action_r = "buster" } },
                { id = "charge", set = { action_r = "charge" } },
                { id = "shield", set = { action_r = "shield" } },
            },
        },
        {
            id = "action_l",
            navi = "megaman",
            fact = "action_l",
            swap_with = "action_r",
            presets = {
                { id = "buster", set = { action_l = "buster" } },
                { id = "charge", set = { action_l = "charge" } },
                { id = "shield", set = { action_l = "shield" } },
            },
        },
    },
    at_defaults = { "hp", "buster_attack", "buster_rapid", "buster_charge" },
    new = {
        -- BR4J starter folder at 0x0801A818 (copied to all 21 navis at new game):
        -- Cannon x3, AirShot x3, Vulcan1 x3, MiniBomb x3, EnergyBomb,
        -- Sword x3, WideSwrd x2, CrackOut x2, Recov10 x3, Recov50,
        -- AreaGrab, Barrier, Atk+10, Roll, GutsMan, NumberMan.
        folder = {
            { chip = "cannon", code = "A" },
            { chip = "cannon", code = "A" },
            { chip = "cannon", code = "A" },
            { chip = "airshot", code = "A" },
            { chip = "airshot", code = "A" },
            { chip = "airshot", code = "A" },
            { chip = "vulcan1", code = "A" },
            { chip = "vulcan1", code = "A" },
            { chip = "vulcan1", code = "A" },
            { chip = "minibomb", code = "A" },
            { chip = "minibomb", code = "A" },
            { chip = "minibomb", code = "A" },
            { chip = "energbom", code = "A" },
            { chip = "sword", code = "A" },
            { chip = "sword", code = "A" },
            { chip = "sword", code = "A" },
            { chip = "wideswrd", code = "A" },
            { chip = "wideswrd", code = "A" },
            { chip = "crakout", code = "A" },
            { chip = "crakout", code = "A" },
            { chip = "recov10", code = "A" },
            { chip = "recov10", code = "A" },
            { chip = "recov10", code = "A" },
            { chip = "recov50", code = "A" },
            { chip = "areagrab", code = "A" },
            { chip = "barrier", code = "A" },
            { chip = "atk-10", code = "A" },
            { chip = "roll", code = "A" },
            { chip = "gutsman", code = "A" },
            { chip = "numbrman", code = "A" },
        },
    },
}
