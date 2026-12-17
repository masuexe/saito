--!strict
-- EXE1 and OSS have no DRAW in the battle banner table. A shared 80x16
-- design uses the two games' own palette slots (see shapes/banners/draw.svg).
local face = {
    "######....#######......####....###.....###",
    "#######...########....######...###.....###",
    "###..###..###..####..########..###.....###",
    "###...###.###...###.####..####.###..#..###",
    "###...###.###...###.###....###.###.###.###",
    "###...###.########..##########.###.###.###",
    "###...###.########..##########.#######.###",
    "###...###.########..##########.###########",
    "###...###.###..###..###....###.###########",
    "###..###..###..####.###....###..####.####.",
    "#######...###...###.###....###..####.####.",
    "######....###...###.###....###...##...##..",
}

local function ink(x: number, y: number): boolean
    local row = face[y - 1]
    return row ~= nil and x >= 19 and string.sub(row, x - 18, x - 18) == "#"
end

local function pixel(x: number, y: number): number
    if ink(x, y) then
        return if y == 7 or y == 8 then 9 else 8
    end
    for dy = -1, 1 do
        for dx = -1, 1 do
            if ink(x + dx, y + dy) then
                return 1
            end
        end
    end
    local u = 2 * x + y
    if y < 4 or y >= 12 or u < 27 or u >= 147 then
        return 0
    end
    return if y == 4 or y == 11 or u < 29 or u >= 145 then 10 else 2
end

return function(): BannerLayout
    local bytes4: { string } = {}
    for col = 0, 9 do
        for y = 0, 15 do
            for x = col * 8, col * 8 + 6, 2 do
                table.insert(bytes4, string.format("%02x", pixel(x, y) + 16 * pixel(x + 1, y)))
            end
        end
    end
    return { x = 80, y = 64, kind = 0, glyphs = gba.tiles(bytes.hex(table.concat(bytes4)), 0, 0x280) }
end
