--!strict
-- EXE2 collision types (self and target flag words per side).

local collision = {}

collision.nothing = new.collision { side0 = 0x00000000, side1 = 0x00000000, row_offset = 0x0 }
collision.navi = new.collision { side0 = 0x08410000, side1 = 0x04210000, row_offset = 0x8 }
collision.navi_target = new.collision { side0 = 0x55800200, side1 = 0xaa800200, row_offset = 0x10 }
collision.attack = new.collision { side0 = 0x80000000, side1 = 0x40000000, row_offset = 0x20 }
collision.hits_navis = new.collision { side0 = 0x15800000, side1 = 0x2a800000, row_offset = 0x28 }
collision.breaking = new.collision { side0 = 0x80000002, side1 = 0x40000002, row_offset = 0x30 }
collision.slash = new.collision { side0 = 0x80002000, side1 = 0x40002000, row_offset = 0x38 }
collision.thrown = new.collision { side0 = 0x80000008, side1 = 0x40000008, row_offset = 0x50 }
collision.piercing = new.collision { side0 = 0x80000004, side1 = 0x40000004, row_offset = 0x58 }
collision.floating_navi = new.collision { side0 = 0x08510000, side1 = 0x04310000, row_offset = 0x80 }
collision.thrown_break = new.collision { side0 = 0x8000000a, side1 = 0x4000000a, row_offset = 0xa8 }
collision.piercing_break = new.collision { side0 = 0x80000006, side1 = 0x40000006, row_offset = 0xb0 }
collision.thrown_slash = new.collision { side0 = 0x80002008, side1 = 0x40002008, row_offset = 0xe0 }
collision.piercing_slash = new.collision { side0 = 0x80002004, side1 = 0x40002004, row_offset = 0x140 }
collision.thrown_piercing = new.collision { side0 = 0x8000000c, side1 = 0x4000000c, row_offset = 0xc8 }
collision.own_body = new.collision { side0 = 0x02010000, side1 = 0x01010000, row_offset = 0x98 }
collision.own_object = new.collision { side0 = 0x20010000, side1 = 0x10010000, row_offset = 0x60 }
collision.guard_breaking = new.collision { side0 = 0x80005000, side1 = 0x40005000, row_offset = 0x190 }
collision.neutral_object = new.collision { side0 = 0x0081000a, side1 = 0x0081000a, row_offset = 0x278 }
collision.everything = new.collision { side0 = 0xff800302, side1 = 0xff800302, row_offset = 0x78 }
collision.hit_by_other_side = new.collision { side0 = 0x55800200, side1 = 0xaa800100, row_offset = 0xa0 }
collision.pushing = new.collision { side0 = 0x80000400, side1 = 0x40000800, row_offset = 0x40 }
collision.pushing_break = new.collision { side0 = 0x80000402, side1 = 0x40000802, row_offset = 0x298 }
-- AE2E `0x080844F0[0x26]`: `0xC1020000` (hits both sides, Invis-piercing, NO Break `0x40`).
collision.mine = new.collision { side0 = 0xc004000c, side1 = 0xc004000c, row_offset = 0x198 }
collision.hits_both_sides = new.collision { side0 = 0x3d800000, side1 = 0x3e800000, row_offset = 0x150 }
collision.hits_all = collision.hits_both_sides
collision.drain = new.collision { side0 = 0x8000400c, side1 = 0x4000400c, row_offset = 0x160 }
collision.wind_strip = new.collision { side0 = 0x80004020, side1 = 0x40004020, row_offset = 0xd8 }
collision.both_sides_break = new.collision { side0 = 0xc0000002, side1 = 0xc0000002, row_offset = 0x1c0 }
collision.both_sides_attack = new.collision { side0 = 0xc0000000, side1 = 0xc0000000, row_offset = 0x2a0 }
collision.chip_destroy_break = new.collision { side0 = 0x8000001e, side1 = 0x4000001e, row_offset = 0xd0 }
collision.slash_break = new.collision { side0 = 0x80002002, side1 = 0x40002002, row_offset = 0x1d0 }
collision.piercing_slash_break = new.collision { side0 = 0x80002006, side1 = 0x40002006, row_offset = 0x1d8 }
collision.poison_mask = new.collision { side0 = 0xa0000002, side1 = 0x50000002, row_offset = 0x280 }
collision.thrown_object = new.collision { side0 = 0xa0000008, side1 = 0x50000008, row_offset = 0x288 }
collision.attack_object = new.collision { side0 = 0xa0000000, side1 = 0x50000000, row_offset = 0x290 }
-- AE2E `gCollisionMaskTable[0x25]` (`Atk1C_ElemBall` `vuln_idx`):
-- Absorbs attacks from both sides (`0xC0000000`), detects opposing push (`0x0C00`), and
-- collides with opposing Navis/obstacles + neutral obstacles, while ignoring own side's Navi/own_object!
collision.elemball_target = new.collision { side0 = 0xd5800f02, side1 = 0xea800f02, row_offset = 0x128 }

-- AE2E `gCollisionMaskTable[0x24]` (`Atk1C_ElemBall` / `Atk27_TreeBomSeed` `self_idx`):
-- Non-crushing (no Break `0x02`, no neutral-obstacle `0x00800000`) so overlapping RockCube/GutsCube does NOT crush!
collision.elemball_self = new.collision { side0 = 0x03010000, side1 = 0x03010000, row_offset = 0x120 }

return collision
