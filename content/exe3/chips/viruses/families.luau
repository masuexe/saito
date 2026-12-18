--!strict
-- Shared by the build editor and the battle. Keep this order stable: virus_feed
-- lists the tiers in controller order, four per family and six for Scuttlst.
-- White and Blue are the distributions in the full GBA battle saves.
-- ready counts from the first entrance update. marker_z is in pixels.
-- The weights are from A6BE 0x0800D793, KillrEye's idle poses from 0x080CC544.
type Family = {
    chip: string, sprite: string?, blade: string?, faces_right: boolean?, preview: number?, with_sprite: boolean?, idle: { number }?, palettes: { number }?,
    base: { number }, white: { number }, blue: { number },
    period: number, weights: { number }?, ready: number, marker_z: number,
}

local families: { Family } = {
    -- Mettaur
    { chip = "mettaur",
      base = { 40, 80, 120, 150 }, white = { 60, 30, 10, 0 }, blue = { 80, 20, 0, 0 }, period = 4, weights = { 8, 4, 2, 1 }, ready = 85, marker_z = 30 },
    -- Bunny
    { chip = "bunny",
      base = { 60, 90, 140, 160 }, white = { 40, 20, 0, 40 }, blue = { 90, 10, 0, 0 }, period = 3, weights = { 4, 4, 4, 4 }, ready = 48, marker_z = 30 },
    -- Spikey
    { chip = "spikey", with_sprite = true,
      base = { 50, 80, 120, 170 }, white = { 50, 20, 0, 30 }, blue = { 50, 20, 0, 30 }, period = 2, weights = { 7, 4, 3, 2 }, ready = 34, marker_z = 30 },
    -- Swordy
    { chip = "swordy", with_sprite = true, blade = "swordy-blade",
      base = { 120, 120, 120, 120 }, white = { 25, 25, 25, 25 }, blue = { 80, 20, 0, 0 }, period = 9, ready = 48, marker_z = 46 },
    -- Jelly
    { chip = "jelly",
      base = { 50, 80, 80, 150 }, white = { 60, 20, 20, 0 }, blue = { 60, 20, 20, 0 }, period = 4, ready = 28, marker_z = 50 },
    -- Mushy
    { chip = "mushy",
      base = { 60, 80, 100, 120 }, white = { 50, 30, 20, 0 }, blue = { 60, 40, 0, 0 }, period = 18, weights = { 4, 4, 4, 4 }, ready = 32, marker_z = 40 },
    -- Momogra faces right and stays underground at rest. Show it after emerging.
    { chip = "momogra", faces_right = true, preview = 4,
      base = { 90, 120, 150, 200 }, white = { 30, 30, 30, 10 }, blue = { 70, 30, 0, 0 }, period = 8, weights = { 4, 4, 4, 4 }, ready = 13, marker_z = 30 },
    -- KillrEye
    { chip = "killreye", sprite = "sensor", idle = { 0, 2, 5, 0 }, palettes = { 0, 3, 6, 9 },
      base = { 100, 100, 100, 150 }, white = { 0, 50, 50, 0 }, blue = { 100, 0, 0, 0 }, period = 10, ready = 28, marker_z = 50 },
    -- Scuttlst
    { chip = "scuttlst", palettes = { 4, 0, 1, 2, 3, 5 },
      base = { 100, 150, 200, 130, 100, 200 }, white = { 0, 0, 0, 0, 0, 100 }, blue = { 0, 50, 0, 0, 50, 0 }, period = 4, ready = 28, marker_z = 50 },
}

return families
