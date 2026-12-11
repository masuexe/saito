--!strict
-- EXE1 `BusterRapidTable` (`AREE 0x08058B96` / `AREJ 0x0805893E`, `rapid 0..5` x open panels `0..5`) and empty-hand flags.
-- Index `5` (`{ 2, 2, 2, 2, 2, 2 }`) is activated by Turn-16 `MAX MODE`.

return {
    recovery = {
        { 4, 8, 12, 16, 20, 24 },
        { 3, 7, 10, 14, 17, 20 },
        { 3, 6, 9, 12, 15, 17 },
        { 2, 5, 7, 10, 13, 15 },
        { 2, 4, 6, 8, 10, 12 },
        { 2, 2, 2, 2, 2, 2 },
    },
    empty_hand = {
        null_family = true,
        fire = false,
        flags = {},
    },
}
