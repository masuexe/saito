--!strict
-- EXE3's NaviCust 5x5 board (centered inside the engine's 7x7 grid), command line row 3, 4-color bar,
-- Style-dependent color compatibility, and ModTools single-slot Error-Code bypass / EX Code metadata.

local board = {}

board.SIZE = 7
board.COMMAND_LINE = 3
board.COLOR_BAR = 4

board.STYLE_FACT = "style_type"
board.UNIVERSAL_COLORS = { "white", "pink", "yellow" }
board.STYLE_COLORS = {
    normal = "",
    guts = "red",
    custom = "blue",
    team = "green",
    shield = "blue",
    ground = "green",
    shadow = "red",
    bug = "dark",
}
board.ERROR_BYPASS_LIMIT = 1
board.EX_CODE_FIELD = "navicust_ex_code"

-- Classic EXE3 ModTools Error IDs shown for flavor when an off-color program uses the automatic bypass slot.
board.ERROR_CODES = {
    sprarmor = "A1",
    brakbust = "A2",
    brakchrg = "A3",
    setgreen = "B1",
    setice = "B2",
    setlava = "B3",
    setsand = "B4",
    setmetal = "B5",
    setholy = "B6",
    custom1 = "C1",
    custom2 = "C2",
    megfldr1 = "E1",
    megfldr2 = "E2",
    block = "F1",
    shield = "F2",
    reflect = "F3",
    shdwshoe = "H1",
    flotshoe = "H2",
    antidmg = "H3",
    gigfldr1 = { normal = "G2G", bug = "G2G", guts = "G2S", shield = "G2S", shadow = "G2S", custom = "G2C", team = "G2C", ground = "G2C" },
    darklcns = { normal = "D2G", bug = "D2G", guts = "D2S", shield = "D2S", shadow = "D2S", custom = "D2C", team = "D2C", ground = "D2C" },
    hubbatc = { normal = "S2G", bug = "S2G", guts = "S2S", shield = "S2S", shadow = "S2S", custom = "S2C", team = "S2C", ground = "S2C" },
}

board.boards = {
    {
        ".......",
        ".ooooo.",
        ".ooooo.",
        ".ooooo.",
        ".ooooo.",
        ".ooooo.",
        ".......",
    },
}

return board
