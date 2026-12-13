--!strict
-- Original EXE1 "!!" flash. Mirror a 16x32 half-burst and pulse its
-- palette every two ticks. This pack needs only its own GBA images.
local half = {
    "0000000000000001",
    "0000001000000012",
    "0000001100000122",
    "0000001210001222",
    "0100001221001222",
    "0111101222444442",
    "0012212224555554",
    "0012222234566554",
    "0001222334566554",
    "0001223334566554",
    "0001223334555554",
    "0001223334555554",
    "0012223334555554",
    "0122333334555554",
    "1222333333455543",
    "0122333333455543",
    "0012233333455543",
    "0001223333455543",
    "0001223333344433",
    "0012233333333333",
    "0122233333344433",
    "1222333333455543",
    "0111222333456543",
    "0000122233455543",
    "0000122233344433",
    "0001222223333322",
    "0001222112222221",
    "0012211001222210",
    "0011100001221100",
    "0110000001210000",
    "0000000001100000",
    "0000000001000000",
}

local function word(n: number): string
    return string.format("%02x%02x0000", n % 256, n // 256)
end

local function cut_in(): Sheet
    local tiles = {}
    for y = 0, 24, 8 do
        for x = 1, 9, 8 do
            for row = y + 1, y + 8 do
                for col = x, x + 6, 2 do
                    table.insert(tiles, string.sub(half[row], col + 1, col + 1) .. string.sub(half[row], col, col))
                end
            end
        end
    end
    -- Offsets from the animation directory in the GBA sheet format.
    local frames = 15
    local pixels = 4 + frames * 20
    local palette = pixels + 4 + 256
    local mini = palette + 2 * 36
    local parts = mini + 8
    local data = { word(0), word(4) }
    for i = 1, frames do
        table.insert(data, word(pixels) .. word(palette + (i % 2) * 36) .. word(mini) .. word(parts))
        table.insert(data, if i == frames then "02008000" else "02000000")
    end
    table.insert(data, word(256) .. table.concat(tiles))
    table.insert(data, word(32) .. "00001f017f02ff0350307e65ff7f" .. string.rep("00", 18))
    table.insert(data, word(32) .. "00001f01bf03ff5f50307f71ff7f" .. string.rep("00", 18))
    table.insert(data, word(4) .. "00018000")
    table.insert(data, word(4) .. "00f0f00202 0000f04202 ff")
    return assert(sprite.sheet(bytes.hex(table.concat(data)), 1, 0x59))
end

return cut_in
