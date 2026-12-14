--!strict
-- Original EXE1 "!!" cut-in flash (30 ticks = 15 frames x 2 ticks, matching OSS 0xDD).
-- Uses 3 distinct 16x32 half-burst sizes (small pop-in/out, medium, large) mirrored
-- horizontally and pulsing with a bright warm-gold/white palette.

local small_half = {
    "0000000000000000",
    "0000000000000000",
    "0000000000000000",
    "0000000000000000",
    "0000000000000000",
    "0000000000000000",
    "0000000000000010",
    "0000000000000121",
    "0000000000001232",
    "0000000000012343",
    "0000000000123454",
    "0000000001234565",
    "0000000012345665",
    "0000000123456665",
    "0000001234566665",
    "0000001234566665",
    "0000000123456665",
    "0000000012345665",
    "0000000001234565",
    "0000000000123454",
    "0000000000012343",
    "0000000000001232",
    "0000000000000121",
    "0000000000000010",
    "0000000000000000",
    "0000000000000000",
    "0000000000000000",
    "0000000000000000",
    "0000000000000000",
    "0000000000000000",
    "0000000000000000",
    "0000000000000000",
}

local med_half = {
    "0000000000000000",
    "0000000000000000",
    "0000000000000010",
    "0000000000000121",
    "0000000000001232",
    "0000000100012343",
    "0000001210123454",
    "0000012321234565",
    "0001012332345665",
    "0012123344456665",
    "0001223445566665",
    "0000123455666665",
    "0000123456666665",
    "0001234566666665",
    "0012345666666665",
    "0123456666666665",
    "0123456666666665",
    "0012345666666665",
    "0001234566666665",
    "0000123456666665",
    "0000123455666665",
    "0001223445566665",
    "0012123344456665",
    "0001012332345665",
    "0000012321234565",
    "0000001210123454",
    "0000000100012343",
    "0000000000001232",
    "0000000000000121",
    "0000000000000010",
    "0000000000000000",
    "0000000000000000",
}

local large_half = {
    "0000000000000001",
    "0000001000000012",
    "0000001100000122",
    "0000001210001222",
    "0100001221001232",
    "0111101222444452",
    "0012212224555564",
    "0012222234566664",
    "0001222334566664",
    "0001223334566664",
    "0001223334566664",
    "0001223334566664",
    "0012223334566664",
    "0122333334566664",
    "1222333333456653",
    "0122333333456653",
    "0012233333456653",
    "0001223333456653",
    "0001223333345543",
    "0012233333334433",
    "0122233333345543",
    "1222333333456653",
    "0111222333456653",
    "0000122233456653",
    "0000122233344433",
    "0001222223333322",
    "0001222112222221",
    "0012211001222210",
    "0011100001221100",
    "0110000001210000",
    "0000000001100000",
    "0000000001000000",
}

local function encode_half(rows: { string }): string
    local tiles = {}
    for y = 0, 24, 8 do
        for x = 1, 9, 8 do
            for row = y + 1, y + 8 do
                for col = x, x + 6, 2 do
                    table.insert(tiles, string.sub(rows[row], col + 1, col + 1) .. string.sub(rows[row], col, col))
                end
            end
        end
    end
    return table.concat(tiles)
end

local function word(n: number): string
    return string.format("%02x%02x0000", n % 256, n // 256)
end

local function cut_in(): Sheet
    -- 15 frames x 2 ticks = 30 ticks: small -> (med, large) x6 -> med -> small.
    local seq = { 1, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 1 }
    local frames = #seq
    local px1 = 4 + frames * 20
    local px2 = px1 + 4 + 256
    local px3 = px2 + 4 + 256
    local px_offs = { px1, px2, px3 }
    local palette = px3 + 4 + 256
    local mini = palette + 2 * 36
    local parts = mini + 8
    local data = { word(0), word(4) }
    for i = 1, frames do
        table.insert(data, word(px_offs[seq[i]]) .. word(palette + (i % 2) * 36) .. word(mini) .. word(parts))
        table.insert(data, if i == frames then "02008000" else "02000000")
    end
    table.insert(data, word(256) .. encode_half(small_half))
    table.insert(data, word(256) .. encode_half(med_half))
    table.insert(data, word(256) .. encode_half(large_half))
    -- Warm white/gold starburst palettes matching OSS 0xDD / EXE2 14-0a.
    table.insert(data, word(32) .. "00003b06fd12bf23ff4fff7fff7f" .. string.rep("00", 18))
    table.insert(data, word(32) .. "0000fd12bf23ff4fff6fff7fff7f" .. string.rep("00", 18))
    table.insert(data, word(4) .. "00018000")
    table.insert(data, word(4) .. "00f0f00202 0000f04202 ff")
    return assert(sprite.sheet(bytes.hex(table.concat(data)), 1, 0x59))
end

return cut_in
