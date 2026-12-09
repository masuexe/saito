--!strict
-- EXE3 collision types (self and target flag words per side).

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
collision.mine = new.collision { side0 = 0xc004000c, side1 = 0xc004000c, row_offset = 0x198 }
collision.hits_both_sides = new.collision { side0 = 0x3f800000, side1 = 0x3f800000, row_offset = 0x150 }
collision.drain = new.collision { side0 = 0x8000400c, side1 = 0x4000400c, row_offset = 0x160 }
collision.wind_strip = new.collision { side0 = 0x80004020, side1 = 0x40004020, row_offset = 0xd8 }
collision.both_sides_break = new.collision { side0 = 0xc0000002, side1 = 0xc0000002, row_offset = 0x1c0 }
collision.chip_destroy_break = new.collision { side0 = 0x8000001e, side1 = 0x4000001e, row_offset = 0xd0 }
collision.slash_break = new.collision { side0 = 0x80002002, side1 = 0x40002002, row_offset = 0x1d0 }
collision.piercing_slash_break = new.collision { side0 = 0x80002006, side1 = 0x40002006, row_offset = 0x1d8 }
collision.poison_mask = new.collision { side0 = 0xa0000002, side1 = 0x50000002, row_offset = 0x280 }
collision.thrown_object = new.collision { side0 = 0xa0000008, side1 = 0x50000008, row_offset = 0x288 }
collision.attack_object = new.collision { side0 = 0xa0000000, side1 = 0x50000000, row_offset = 0x290 }
collision.pushing_break = new.collision { side0 = 0x80000402, side1 = 0x40000802, row_offset = 0x298 }
collision.push_back = new.collision { side0 = 0x80000800, side1 = 0x40000400, row_offset = 0x2a0 }
collision.slash_object = new.collision { side0 = 0xa0002000, side1 = 0x50002000, row_offset = 0x2a8 }
collision.thrown_break_object = new.collision { side0 = 0xa000000a, side1 = 0x5000000a, row_offset = 0x2b0 }
collision.thrown_piercing_break = new.collision { side0 = 0x8000000e, side1 = 0x4000000e, row_offset = 0x2b8 }
collision.hits_enemy_actors_only = new.collision { side0 = 0x05000000, side1 = 0x0a000000, row_offset = 0x2c0 }
-- Rush bite: thrown (0x08, hits Mole/Submerged) | piercing (0x04, hits Invis/Flash) | breaking (0x02) | shadow/guard bypass (0x1000).
collision.rush_bite = new.collision { side0 = 0x8000100e, side1 = 0x4000100e, row_offset = 0x2c8 }
-- Actor-only push/pull (A6BE ColRows 0x4A/0x4B: Wind/Fan AirGust, Lance): pushes/pulls navis, never slides cubes/obstacles.
collision.wind_push = new.collision { side0 = 0x80080000, side1 = 0x40000080, row_offset = 0x2d0 }
collision.wind_pull = new.collision { side0 = 0x80000080, side1 = 0x40080000, row_offset = 0x2d8 }
-- Synthetic target masks (no distinct ROM collision-table row; row_offset defaults to 0).
collision.hits_obstacles = new.collision { side0 = 0x30800000, side1 = 0x30800000 }
collision.hits_enemy_navi_only = new.collision { side0 = 0x04000000, side1 = 0x08000000 }

return collision
