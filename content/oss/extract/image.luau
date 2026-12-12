--!strict
-- The battle overlay and core stay resident. Graphics in different
-- overlay slots can have identical RAM addresses, so resolve each in
-- its own image, never by probing all overlays for the first match.
local image = {}

function image.open(rom: Rom): BattleImage
    local core, core_base = rom:overlay(0)
    local battle, battle_base = rom:overlay(9)
    local ui, ui_base = rom:overlay(210)
    return {
        rom = rom,
        core = core, core_base = core_base,
        battle = battle, battle_base = battle_base,
        ui = ui, ui_base = ui_base,
    }
end

function image.overlay(memory: BattleImage, logical: number): (Bytes, number)
    local physical = memory.core:u32(0x0207_2238 - memory.core_base + 8 * logical)
    return memory.rom:overlay(physical)
end

function image.chip(memory: BattleImage, id: number): number
    return 0x0208_2E44 - memory.core_base + (if id == 255 then 0 else id) * 32
end

return image
