--!strict
-- Playable navis in `BR4J` (21 selectable navis: IDs 0..=12 and 15..=22; slots 13 and 14 are unused).
-- Table addresses follow `docs/exe45/notes/tactics-menu.md` §7 (23-entry tables indexed by NaviStats +0x23).

local navis = {}

navis.COUNT = 23
navis.WINDOW_PALETTES_TABLE = 0x0802_1998
navis.OBJ_PALETTES_TABLE = 0x0802_19F4
navis.EMBLEMS_TABLE = 0x0802_1A50
navis.PORTRAITS_TABLE = 0x0802_1AAC

local PLAYABLE: { { id: number, key: string } } = {
    { id = 0, key = "megaman" },
    { id = 1, key = "roll" },
    { id = 2, key = "gutsman" },
    { id = 3, key = "windman" },
    { id = 4, key = "searchman" },
    { id = 5, key = "fireman" },
    { id = 6, key = "thunderman" },
    { id = 7, key = "protoman" },
    { id = 8, key = "numberman" },
    { id = 9, key = "metalman" },
    { id = 10, key = "junkman" },
    { id = 11, key = "aquaman" },
    { id = 12, key = "woodman" },
    { id = 15, key = "starman" },
    { id = 16, key = "shadowman" },
    { id = 17, key = "knightman" },
    { id = 18, key = "napalmman" },
    { id = 19, key = "iceman" },
    { id = 20, key = "elecman" },
    { id = 21, key = "plantman" },
    { id = 22, key = "bass" },
}

navis.playable = PLAYABLE

function navis.keys(): { [number]: string }
    local out: { [number]: string } = {}
    for _, entry in PLAYABLE do
        out[entry.id] = entry.key
    end
    return out
end

return navis
