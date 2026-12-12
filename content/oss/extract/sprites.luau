--!strict
local image = require("./image")

local function archive(memory: BattleImage, arm9: Bytes, slot: number): Bytes
    -- ARM9's first autoload segment starts at +0x27600. Its ITCM
    -- SpritePointersList at 0x01FFC374 has 390 address/overlay pairs.
    local at = 0x27600 + 0x4374 + slot * 8
    local address, logical = arm9:u32(at), arm9:u32(at + 4)
    if logical ~= 0 then
        local raw = image.overlay(memory, logical)
        if slot >= 325 then
            return raw
        end
        local expanded = assert(raw:lz77(0), "Invalid sprite stream " .. slot)
        return expanded:sub(4, expanded:len() - 4)
    end
    local source, base = memory.battle, memory.battle_base
    if address < base then
        source, base = memory.core, memory.core_base
    end
    return source:sub(address - base, source:len() - (address - base))
end

return function(memory: BattleImage, names: AssetNames): { Sheet }
    local rom = memory.rom
    local arm9 = rom:bytes(rom:u32(0x20), rom:u32(0x2C)):blz()
    local out: { Sheet } = {}
    local sprites = names.sprites or {}
    for slot = 0, 389 do
        local category, id = slot // 256, slot % 256
        if slot >= 325 then
            category, id = 0x20, slot - 325
        end
        if sprites[category] and sprites[category][id] then
            local raw = archive(memory, arm9, slot)
            local sheet = if category == 0x20 then sprite.portrait(raw, category, id) else sprite.sheet(raw, category, id)
            assert(sheet, "Invalid sprite " .. slot)
            table.insert(out, sheet)
        end
    end
    return out
end
