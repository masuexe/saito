--!strict
-- EXE2's buster rapid recovery table (`AE2E` `0x080893D4` / `AE2J` `0x08089148`):
-- Indexed by Rapid stat (`0..4`) and open panels ahead (`0..5`).

return {
    recovery = {
        { 4, 8, 12, 16, 20, 24 },
        { 3, 7, 10, 14, 17, 20 },
        { 3, 6, 9, 12, 15, 17 },
        { 2, 5, 7, 10, 13, 15 },
        { 2, 4, 6, 8, 10, 12 },
    },
    empty_hand = { null_family = false, fire = false, flags = {} },
}
