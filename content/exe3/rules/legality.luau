--!strict
-- EXE3 build legality data: chip codes and NaviCust program colors that exist in ROM tables
-- (so replays and `validate` still understand them) but cannot be obtained through normal gameplay.

return {
    unobtainable = {
        chip_codes = {
            ["bub-v"] = { "*" },
            bublside = { "*" },
            ["heat-v"] = { "*" },
            heatside = { "*" },
            zapring1 = { "*" },
            ["yo-yo1"] = { "*" },
            metagel1 = { "*" },
            panic = { "*" },
            mettaur = { "E", "M", "O" },
            bunny = { "A", "I", "L" },
            spikey = { "A", "R", "U" },
            swordy = { "D", "I", "O" },
            jelly = { "J", "L", "R" },
            mushy = { "M", "S", "Y" },
            momogra = { "M", "O", "U" },
            killreye = { "I", "L", "R" },
            scuttlst = { "D", "E", "R" },
            sandstge = { "*" },
            metlstge = { "*" },
        },
        navicust_colors = {
            ["hp-500"] = { "white", "pink" },
            ["reg-5"] = { "pink" },
        },
    },
}
