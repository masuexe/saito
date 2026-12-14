--!strict
-- EXE1 collision types: distinct `row_offset` multiples of 8 (`lint::duplicate_collision_types`)
-- and no EXE6 `0x80` self-bit targets (`lint::self_bit_targets`).

return {
    player_self = new.collision {
        id = "player-self",
        side0 = 0x08410000,
        side1 = 0x04210000,
        row_offset = 0x00,
    },
    player_floating = new.collision {
        id = "player-floating",
        side0 = 0x08510000,
        side1 = 0x04310000,
        row_offset = 0x08,
    },
    player_target = new.collision {
        id = "player-target",
        side0 = 0x55800200,
        side1 = 0xaa800200,
        row_offset = 0x10,
    },
    nothing = new.collision {
        id = "nothing",
        side0 = 0x00000000,
        side1 = 0x00000000,
        row_offset = 0x18,
    },
    panel_convert = new.collision {
        id = "panel-convert",
        side0 = 0x00000000,
        side1 = 0x00000000,
        row_offset = 0x20,
    },
    thrown_obstacle = new.collision {
        id = "thrown-obstacle",
        side0 = 0x80000008,
        side1 = 0x40000008,
        row_offset = 0x28,
    },
    thrown_obstacle_target = new.collision {
        id = "thrown-obstacle-target",
        side0 = 0x3d800000,
        side1 = 0x3e800000,
        row_offset = 0x30,
    },
    attack = new.collision {
        id = "attack",
        side0 = 0x80000000,
        side1 = 0x40000000,
        row_offset = 0x38,
    },
    slash = new.collision {
        id = "slash",
        side0 = 0x80002000,
        side1 = 0x40002000,
        row_offset = 0x40,
    },
    breaking = new.collision {
        id = "breaking",
        side0 = 0x8000000a,
        side1 = 0x4000000a,
        row_offset = 0x48,
    },
    punch = new.collision {
        id = "punch",
        side0 = 0x80000400,
        side1 = 0x40000800,
        row_offset = 0x88,
    },
    ally_target = new.collision {
        id = "ally-target",
        side0 = 0x15800000,
        side1 = 0x2a800000,
        row_offset = 0x50,
    },
    enemy_only = new.collision {
        id = "enemy-only",
        side0 = 0x15000000,
        side1 = 0x2a000000,
        row_offset = 0x90,
    },
    ally_and_obstacle = new.collision {
        id = "ally-and-obstacle",
        side0 = 0x15800000,
        side1 = 0x2a800000,
        row_offset = 0x58,
    },
    obstacle_self = new.collision {
        id = "obstacle-self",
        side0 = 0x0081000a,
        side1 = 0x0081000a,
        row_offset = 0x60,
    },
    rock_target = new.collision {
        id = "rock-target",
        side0 = 0xff800002,
        side1 = 0xff800002,
        row_offset = 0x80,
    },
    -- Allied summons (Anubis, Candle, Remobit tower, Dynamyt, Lockon turret: ColAttr[28]/[10]):
    -- hit by opposing attacks and thrown obstacles, immune to owner's own attacks.
    summon_self = new.collision {
        id = "summon-self",
        side0 = 0x2001000a,
        side1 = 0x1001000a,
        row_offset = 0x98,
    },
    summon_target = new.collision {
        id = "summon-target",
        side0 = 0x55800002,
        side1 = 0xaa800002,
        row_offset = 0xa0,
    },
    piercing = new.collision {
        id = "piercing",
        side0 = 0x80000004,
        side1 = 0x40000004,
        row_offset = 0x68,
    },
    any_actor = new.collision {
        id = "any-actor",
        side0 = 0x3d800000,
        side1 = 0x3e800000,
        row_offset = 0x70,
    },
    attack_object = new.collision {
        id = "attack-object",
        side0 = 0xa0000000,
        side1 = 0x50000000,
        row_offset = 0x78,
    },
}
