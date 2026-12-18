--!strict
-- BR4J navi numbers are sparse. Keep the ROM index for animation and the HUD.
-- HP growth / limits: 0803038C / 08000F94. Slot 1 and 2 delays: 08024228.
-- BusterUPs: fixed item 0x22 rewards by navi in the 080739B0 map lists.
-- Slot names in saved builds predate the full roster ("shield" is slot 1).
export type Skill = { move: string, ticks: number, gain: number, scale: number, base: number }
local function skill(move: string, ticks: number, gain: number, scale: number, base: number?): Skill
    return { move = move, ticks = ticks, gain = gain * 0x100, scale = scale, base = base or 0 }
end

local guard = skill("guard", 0, -11, 0)
local roster: { [string]: {
    index: number, element: ElementName, initial: number, limit: number, buster_ups: number, icons: { number },
    charge: Skill, shield: Skill,
} } = {
    megaman = {
        index = 0, element = "null", initial = 100, limit = 1000, buster_ups = 2, icons = { 0, -55 },
        charge = skill("shot", 60, 10, 10), shield = guard,
    },
    roll = {
        index = 1, element = "null", initial = 100, limit = 900, buster_ups = 1, icons = { 0, -67 },
        charge = skill("arrow", 20, 10, 10), shield = skill("barrier", 180, -11, 0),
    },
    gutsman = {
        index = 2, element = "null", initial = 200, limit = 1300, buster_ups = 4, icons = { -8, -59 },
        charge = skill("hammer", 100, 15, 10, 50), shield = skill("machine", 0, 1, 5),
    },
    windman = {
        index = 3, element = "null", initial = 100, limit = 1000, buster_ups = 2, icons = { -12, -84 },
        charge = skill("suction", 0, -11, 0), shield = skill("fan", 0, -11, 0),
    },
    searchman = {
        index = 4, element = "null", initial = 200, limit = 1200, buster_ups = 2, icons = { 0, -64 },
        charge = skill("scope", 80, 20, 5), shield = guard,
    },
    fireman = {
        index = 5, element = "fire", initial = 300, limit = 1400, buster_ups = 2, icons = { 3, -72 },
        charge = skill("flame", 60, 10, 30), shield = guard,
    },
    thunderman = {
        index = 6, element = "elec", initial = 200, limit = 1400, buster_ups = 2, icons = { -4, -72 },
        charge = skill("thunder", 60, 10, 10, 30), shield = guard,
    },
    protoman = {
        index = 7, element = "null", initial = 200, limit = 1000, buster_ups = 2, icons = { -1, -62 },
        charge = skill("sword", 40, 0, 20, 20), shield = guard,
    },
    numberman = {
        index = 8, element = "null", initial = 100, limit = 1000, buster_ups = 2, icons = { -5, -70 },
        charge = skill("dice", 90, 10, 10), shield = guard,
    },
    metalman = {
        index = 9, element = "null", initial = 300, limit = 1300, buster_ups = 2, icons = { -5, -79 },
        charge = skill("blade", 60, 15, 20), shield = skill("fist", 120, 20, 30, 60),
    },
    junkman = {
        index = 10, element = "null", initial = 100, limit = 1100, buster_ups = 2, icons = { 4, -60 },
        charge = skill("press", 90, 20, 20, 40), shield = skill("polter", 90, 0, 20, 40),
    },
    aquaman = {
        index = 11, element = "aqua", initial = 100, limit = 1000, buster_ups = 2, icons = { -6, -60 },
        charge = skill("aqua", 30, 10, 20), shield = guard,
    },
    woodman = {
        index = 12, element = "wood", initial = 300, limit = 1500, buster_ups = 2, icons = { -9, -77 },
        charge = skill("forest", 70, 15, 20, 20), shield = skill("leaves", 80, 10, 10),
    },
    starman = {
        index = 15, element = "null", initial = 100, limit = 900, buster_ups = 2, icons = { 2, -65 },
        charge = skill("star", 70, 10, 10, 20), shield = guard,
    },
    shadowman = {
        index = 16, element = "null", initial = 200, limit = 1200, buster_ups = 2, icons = { 0, -88 },
        charge = skill("shuriken", 70, 10, 20, 40), shield = skill("shadow", 120, -11, 0),
    },
    knightman = {
        index = 17, element = "null", initial = 300, limit = 1300, buster_ups = 4, icons = { 0, -84 },
        charge = skill("ball", 180, 10, 30, 50), shield = skill("spin", 80, 10, 10, 50),
    },
    napalmman = {
        index = 18, element = "fire", initial = 300, limit = 1300, buster_ups = 2, icons = { 0, -75 },
        charge = skill("napalm", 180, 30, 20, 60), shield = skill("bomb", 90, 10, 30),
    },
    iceman = {
        index = 19, element = "aqua", initial = 100, limit = 900, buster_ups = 1, icons = { 0, -48 },
        charge = skill("ice", 60, 10, 20, 30), shield = guard,
    },
    elecman = {
        index = 20, element = "elec", initial = 100, limit = 1400, buster_ups = 2, icons = { 0, -78 },
        charge = skill("electric", 120, 10, 20), shield = guard,
    },
    plantman = {
        index = 21, element = "wood", initial = 100, limit = 1500, buster_ups = 2, icons = { 0, -82 },
        charge = skill("plant", 60, 0, 10, 10), shield = guard,
    },
    bass = {
        index = 22, element = "null", initial = 300, limit = 1300, buster_ups = 2, icons = { -8, -80 },
        charge = skill("burst", 180, 30, 20, 80), shield = skill("rapid", 80, 10, 3),
    },
}

return roster
