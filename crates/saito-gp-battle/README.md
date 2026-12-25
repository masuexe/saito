# Battle Chip GP simulation

`saito-gp-battle` simulates the complete Japanese A89J program battle engine
(all **190 / 190** Program Chips, all **49 / 49** Navis, all **7 / 7** fields,
all **3 / 3** AI Slot-In hooks, and dual-player manual Slot-In PvP mode),
verified against live mGBA A89J captures through Rounds 13–46. The host
supplies an [immutable catalog and two physical decks](../exegp-compat/README.md).
The library runs entirely in Rust and performs no file I/O. It has no window,
emulator, SRAM or Saito profile dependency.

## Run a trace

Point `SAITO_EXEGP_ROM` at your original Japanese or US image. Both use the A89J preview rules. From the workspace root,
run a measured opening or supply two editor drafts.

```sh
cargo run --locked -p saito-gp-battle --example gp-trace -- --r14
cargo run --locked -p saito-gp-battle --example gp-trace -- --r14 6A51
cargo run --locked -p saito-gp-battle --example gp-trace -- --r13
cargo run --locked -p saito-gp-battle --example gp-trace -- --r12
cargo run --locked -p saito-gp-battle --example gp-trace -- left.gp.toml right.gp.toml E2EA 0
```

For custom decks the final arguments are the hexadecimal word immediately before selection and
the initial field (0–6). The example reads these files without modifying them.
It prints a transition for every attempt, including misses and actions with
zero HP change.

### Custom previews and PvP mode

The editor and custom CLI use `Battle::preview` (standard AI opponent Slot-In)
or `Battle::preview_pvp` (dual-player manual Slot-In on both Left and Right
sides via `can_press_side` / `press_side`, with AI Slot-In disabled via A89J's
Link flag `stage[6] & 0x10`).

On all seven fields (`0..=6`: Normal, Lava, Ice, Grass, Aluminum, Hole and
Poison), **all 49 Navis (`200..=248`)** and **all 190 Program Chips (`1..=190`)**
are supported in ordinary slots (`1..=9`) and `R`/`L` Slot-In sockets, including:
- All single-hit, elemental, multi-hit, Meteors/random-hit, GaiaSword, Spice,
  Hole-only, Pierce, Break, Delete, Jealousy, MindControl, Poltergeist, and
  Collect chips.
- All Barriers, Auras (threshold pierce & weakness shatter), Invis, DropDown,
  PopUp, StoneBody, Wind/Fan, RockCube, Prism, Balloons, TimeBomb, Remobit,
  Sparker, Anubis, and Slot-6 end-of-turn triggers.
- Paralysis (`ZapRing`, `MagBomb`, Navi paralysis), `Candle` (heals & cures
  paralysis without triggering `BadMed`), `BadMed` (reverses `Recover`),
  `Atk+`/`Elem+40`/`Navi+` buffs, `SlowGauge`/`FastGauge`, `PanelGrab`/`AreaGrab`,
  `AirShoes`, `Undershirt`, and all Counters & Traps (`0x03A0..0x43C0`).
- All 3 A89J AI Slot-In hooks: Turn-Start (`0x0802E978`), Regular (`0x0802EC7C`),
  and Pre-Navi (`0x0802F0BC`).
- Live mGBA verification fixtures `exegp-r43.json` through `exegp-r46.json`
  (69 battles, 2,420 frame-exact records) on top of R1–R42 regression checks.

For a MegaMan mirror with only R = 16 and L = 1 on both sides, use
`E2EA`. After step 22 both Navis have 200 HP and both gauges read 60.
Without input, the opponent enters L and wins with 50 HP. Calling
`press(Socket::L)` here registers the player's Cannon first. Both
Cannons enter, the opponent misses and the player wins with 100 HP.

[Elemental Navi mirrors](https://github.com/masuexe/rockmanexe-reverse/blob/84cde79/docs/exegp/notes/round32-elemental-mirrors.md)
break each speed tie independently. In the Navi phase the second draw
selects the first actor (even left, odd right). IceMan and ElecMan
check accuracy on draw five and the reply on draw four, hitting through
89 and 94 respectively. FireMan and WoodMan skip accuracy, spending
four draws then three. These counts exclude the victory draw.
With empty grids at `E2EA`, IceMan reaches a lottery at 20 HP each.
ElecMan ends at 290 / 270 HP and the left side wins on HP lost.

On field 0, [R20 Navi previews](https://github.com/masuexe/rockmanexe-reverse/blob/abc111b/docs/exegp/notes/round20-navis.md)
support 200 against Roll (201) or ProtoMan (203) in either order. Leave R/L
empty and use supported neutral single-hit attacks or empty grids. Roll
acts after 200 and recovers up to 50 HP even when the attack misses,
[is absorbed by Barrier](https://github.com/masuexe/rockmanexe-reverse/blob/1af0d10/docs/exegp/notes/round22-roll.md)
or ends the fight. ProtoMan acts before 200 and deals 60 damage on an unblocked hit.
[The fifth draw](https://github.com/masuexe/rockmanexe-reverse/blob/0fe2553/docs/exegp/notes/round21-navis.md)
selects one position on the original opposing path, including spent,
empty and destroyed slots. A victory draw comes after targeting.

[Roll and ProtoMan can also face each other](https://github.com/masuexe/rockmanexe-reverse/blob/f6710ba/docs/exegp/notes/round26-roll-blues.md)
in either order on field 0. Leave R/L empty. Both grids may be empty or
use supported neutral attacks, swords and Barrier. ProtoMan acts first
in the Navi phase and hits on rolls through 93. A miss or a blocked hit
takes four draws. An unblocked hit takes a fifth draw to select a target.
Roll hits through 86 and recovers up to 50 HP even on a miss.

[Roll and ProtoMan mirrors](https://github.com/masuexe/rockmanexe-reverse/blob/9c23f18/docs/exegp/notes/round27-navi-mirrors.md)
use the same field and deck restrictions. The second draw of the Navi
phase breaks the speed tie (even for left, odd for right). The first
actor checks accuracy on draw five, the second on draw four of its own
action. Roll hits through 84 and ProtoMan through 95. Only an unblocked
ProtoMan hit takes an extra target draw, even on an empty grid.

[Normal Navi (239) can face Roll or ProtoMan](https://github.com/masuexe/rockmanexe-reverse/blob/d1ec29d/docs/exegp/notes/round28-normal-navi.md)
in either order on field 0 with empty R/L. Both grids may be empty or
use supported neutral single-hit attacks, swords and Barrier. Normal
Navi acts first in the Navi phase. Its fourth draw hits through 75
against Roll and 77 against ProtoMan. Both replies skip the accuracy
draw against defense 75. Roll uses three draws and heals up to 50 HP.
ProtoMan takes three draws if blocked and a fourth to select a target
otherwise. These counts exclude any victory draw.

[Roll against IceMan, FireMan, ElecMan or WoodMan](https://github.com/masuexe/rockmanexe-reverse/blob/20edc55/docs/exegp/notes/round34-roll-elemental.md)
works in either order. All four attack first in the Navi phase and
hit through 90, 89, 87 and 87 respectively. Roll checks accuracy on
her fourth draw against IceMan (83) and ElecMan (91). Against FireMan
and WoodMan she takes only three draws. She heals up to 50 HP even
on a miss or a blocked hit. With empty grids at `E2EA`, WoodMan
takes Roll from 400 to 320 HP. Roll replies for 50 and heals to 370.
After ten turns Roll wins with 150 HP lost to WoodMan's 500.

[ProtoMan against IceMan, FireMan, ElecMan or WoodMan](https://github.com/masuexe/rockmanexe-reverse/blob/65b7924/docs/exegp/notes/round35-blues-elemental.md)
works in either order. All four act before ProtoMan, even FireMan
at the same speed. Against IceMan, ProtoMan checks accuracy on draw
four (hit through 92) and targets on draw five. Against the other
three he skips accuracy and targets on draw four. A miss or a blocked
hit skips targeting. An unblocked hit deals 60 damage to the Navi
and selects one position on the original path. Selecting an empty
or destroyed slot never redirects the hit.

[Normal Navi against IceMan, FireMan, ElecMan or WoodMan](https://github.com/masuexe/rockmanexe-reverse/blob/654f004/docs/exegp/notes/round33-normal-elemental.md)
also works in either order. The elemental Navi acts first, deals base
damage and skips accuracy against defense 75. Normal Navi checks
accuracy on its fourth draw, hitting through 74, 93, 82 and 97
respectively. With both grids empty at `E2EA`, ElecMan wins at 270 HP
against Normal Navi at 300 HP. They lost 180 and 200 HP respectively.

For 200 on the left against 210 or 239 on the right, the opponent can
also use R with chip 16, L with chip 1, or both. Leave the player's
sockets empty. Slots 1–9 can all be empty or contain supported neutral
single-hit attacks. Swords, Barrier and manual insertion remain outside this
[measured setup](https://github.com/masuexe/rockmanexe-reverse/blob/e5147be/docs/exegp/notes/round18-navi-combat.md#mixed-opponent-r-and-l).

R19 also supports the reverse socket assignment for these two matchups.
Equip the player with R = 16 and L = 1, leaving both opposing sockets empty.
The same neutral program limits apply. A player can also request an entry
after reselection or after the first inserted attack.

The [R17 captures](https://github.com/masuexe/rockmanexe-reverse/blob/d2c8f3f/docs/exegp/notes/round17-neutral-navis.md)
cover two layouts. All five opponents act before 200. A miss still
spends SP and adds gauge. A hit by 210 also damages every living program
on the opponent's current path, including those that have acted.

In the R18 pairings water beats fire, fire beats wood, wood beats electric
and electric beats water. The advantaged Navi acts first and deals 1.6× AP
rounded up to the next ten on each target. An elemental Navi attacking a
neutral opponent gets priority only. IceMan (208) acts before WoodMan (211)
and ElecMan (210) acts before FireMan (209) by SP. Both pairs deal
base damage. In a 239 mirror the first action spends a tie draw before
the accuracy roll.

On field 0, Barrier (145) works in ordinary slots for any pairing of
200, 201, 203 and 239, including mirrors. It also works for all four
against any of 208–211 in either order, and for all pairings among
208–211 including mirrors. Leave R/L empty except for the Cannon setup below.
Other programs must be supported single-hit attacks with no element. The
[sword rules](#swords-in-ordinary-slots) below apply to 36–38.
For a 200 mirror, the player can equip only L = 1 and the opponent
only slot 1 = 145. With seed `3F52`, press L after the shield activates.
It absorbs Cannon and the following charge shot deals 50 damage.
A miss preserves the shield for the rest of the turn. The next successful
attack consumes it and deals no damage to the Navi or its programs.
[Unused protection expires at settlement](https://github.com/masuexe/rockmanexe-reverse/blob/63a21d8/docs/exegp/notes/elemental-programs.md#unused-barrier-at-the-turn-boundary).
In that case `Action::Field` takes the settlement draw and the subsequent
`Action::Restore` takes none.

If both Navis survive turn 10, the final event restores selected SP and
reports [the cartridge decision](https://github.com/masuexe/rockmanexe-reverse/blob/95a35ca/docs/exegp/notes/round23-decision.md)
as `Action::Decision`. A KO still ends the battle immediately.

1. The side with fewer destroyed chips wins. Count occupied slots with zero
   HP across both the grid and R/L after pending socket clears.
2. If those counts match, the side missing less Navi HP wins. Each Navi
   uses its own maximum HP, so healing can change the result.
3. If both losses also match, one extra draw selects left on even and right
   on odd. An earlier shield expiry already paid the field draw.

`Decision::winner` identifies the winning side. The reason carries the
deciding counts or losses in left/right order, or `DecisionReason::Lottery`.
Further calls to `advance()` return `Stop::Decided` with the same decision
and leave the state unchanged.

Other inputs fall back to `Battle::new` with its original limits. The editor's manual
debugger continues to use the program trial rules.

Each attack adds 5 to each gauge below 100. In a custom preview, call
`Battle::can_press(Socket::R)` or `Battle::can_press(Socket::L)` after a
regular program, Navi action, reselection, completed inserted attack, or
opponent short entry (without interrupting a pending socket pair). Use
`press(slot)` to register the chosen socket in that window. The returned
entry event consumes one draw and resets the player's gauge. This API
models decisions at action boundaries. It does not simulate the
frame-by-frame button polling of the original.

`advance()` checks the opponent after selections, actions and player entries.
At gauge 70 or higher an eligible R takes priority. Otherwise an eligible L
can enter from 60. A failed check preserves the word. An opponent entry
consumes two draws and resets the opponent gauge. When both attacks are
pending they use the same initiative comparison as a program pair.

A socket must be populated and unregistered to enter. Each side registers
a given socket at most once per battle, including short entries. HP and SP
only determine whether the selected attack can run. A miss spends SP.
`State::player_socket_hp` and `State::opponent_socket_hp` track R and L in
that order. At the settlement of the turn following registration the
registered socket loses all HP, even
on a short entry that left its SP intact.
For frame numbers and probe conditions see the
[R16 captures](https://github.com/masuexe/rockmanexe-reverse/blob/7bc8b4b/docs/exegp/notes/round16-player-slot-in.md).

Inserted attacks use the same supported single-hit effects as ordinary slots.
They can damage pending chips or end the battle without consuming a program
pair. An unsupported opponent attack returns `Stop::SlotIn { chip }`.
For an unsupported player attack, `press` returns a `TurnError`. Both leave
the pre-entry word, HP, SP and gauges unchanged.

The [R15 captures](https://github.com/masuexe/rockmanexe-reverse/blob/211f5ac/docs/exegp/notes/round15-slot-in.md)
show that chip 85 leaves all program HP intact. The empty-socket mirror
reaches player defeat at frame 13057 with word 4281. Only victory consumes
an extra draw in the observed endings.

### Swords in ordinary slots

Chips 36–38 work on either grid for any pairing of MegaMan (200),
Roll (201), ProtoMan (203) and Normal Navi (239), including mirrors.
They also work for [MegaMan against IceMan, FireMan, ElecMan or WoodMan](https://github.com/masuexe/rockmanexe-reverse/blob/4b8eddb/docs/exegp/notes/round30-elemental-swords.md)
(208–211) in either order. Roll, ProtoMan and Normal Navi can
face the same four with swords on either grid. In these mixed matches
the elemental Navi acts first in the Navi phase and deals base damage
on a hit.
[Two different elemental Navis](https://github.com/masuexe/rockmanexe-reverse/blob/e7c037e/docs/exegp/notes/round31-elemental-matchups.md)
from the same four can also face each other. Each of the four can
also use swords in a mirror. A neutral sword keeps
its own damage even if its owner has the elemental advantage.
At `E2EA` give left ElecMan only 36 in slot 1 and the right Navi
chip 4 in slots 1, 3, 6 and 7. The sword deals 30 against either
IceMan or FireMan. ElecMan then deals 40 against IceMan and 20
against FireMan, including each surviving chip on the selected path.

Use field 0 with both R/L pairs empty. The swords can repeat and mix with
each other, Barrier (145) and supported neutral single-hit attacks.
Leave out elemental attacks.

[Against Barrier](https://github.com/masuexe/rockmanexe-reverse/blob/87ca3d4/docs/exegp/notes/round24-sword-barrier.md),
a miss leaves the shield active. A blocked hit consumes it. Both skip
the random target draw. Chips 36 and 37 take two draws. Chip 38
takes three except on the 180-damage branch against WoodMan, which
takes two. A blocked ProtoMan attack takes four draws against 200,
201, 203 or 208 and three against 209, 210, 211 or 239.

Each unblocked hit damages the opposing Navi and one position on the original
[three-slot path](https://github.com/masuexe/rockmanexe-reverse/blob/0fe2553/docs/exegp/notes/round21-swords.md).
Spent slots still take damage. Empty and destroyed slots consume the target
draw without redirecting the hit. Draw counts below exclude the initiative
tie draw and any victory draw.

- [Chip 36](https://github.com/masuexe/rockmanexe-reverse/blob/abc111b/docs/exegp/notes/round20-swords.md)
  deals 30 times the turn number. The third draw picks the target.
  With 36 alone in left slot 1, seed `428D` against
  `[1,0,7,0,0,19,23,0,0]` hits slot 3, the middle position.
- [Muramasa (37)](https://github.com/masuexe/rockmanexe-reverse/blob/1af0d10/docs/exegp/notes/round22-muramasa.md)
  deals 10 at full health. Otherwise it uses the attacking Navi's missing
  HP at the moment of attack, rounded down to a multiple of ten. Missing
  1–9 HP yields a zero-damage hit that still takes the third draw.
  [Roll uses her own 400 HP maximum](https://github.com/masuexe/rockmanexe-reverse/blob/d272111/docs/exegp/notes/round25-roll-swords.md).
  After she heals from 280 to 330 HP through Barrier, the next Muramasa
  deals 70. If she takes another 120 damage first, it deals 190.
- [Variable Sword (38)](https://github.com/masuexe/rockmanexe-reverse/blob/1af0d10/docs/exegp/notes/round22-variable.md)
  uses the second draw modulo four to select damage and accuracy together
  from `(70,65)`, `(80,72)`, `(90,72)` and `(180,74)` in that order.
  Usually the third draw checks accuracy and only unblocked hits take
  a fourth draw for targeting. Against WoodMan (defense 73), the limits
  are 92, 99, 99 and 101. Only the last branch skips accuracy and uses
  the third draw for targeting. At seed `008F`, give MegaMan only 38 in
  slot 6 and WoodMan chip 4 in slots 1, 3 and 6. The third draw (`2F94`)
  selects spent slot 1. The sword destroys the chip and leaves WoodMan
  at 420 HP.
  [Against Normal Navi](https://github.com/masuexe/rockmanexe-reverse/blob/9c72063/docs/exegp/notes/round29-normal-swords.md),
  the 180-damage branch has a limit of 99. It still takes the accuracy
  draw even though every possible roll hits. At seed `0014`, 200 with
  38 in slot 1 rolls 99 against 239 with 145 in slot 1. The sword
  consumes Barrier and the charge shot leaves 239 at 450 HP.

### Round 14

`--r14` and the editor’s KO 示例 use the [verified mirror opening](../exegp-compat/src/battle/turn/mirror.rs).
Both Navis are 200. The two decks differ. The Rust engine computes events from
selection through the lethal hit, including SP restoration, gauge changes and
the extra KO draw. The same automatic selection rules choose L (record 22)
for the two successful insertions below. These fixed examples disable player input.
The preview ends on KO.

| Seed | Actions | Opponent Slot-In | Final HP | Final word |
|---|---|---|---|---|
| E2EA (default) | 19 | L between Navi attacks | 10 / 0 | E32D |
| 1B7D | 16 | L after both Navis | 200 / 0 | C792 |
| 6A51 | 15 | No insertion | 180 / 0 | 4FAE |

Call `Battle::mirror(catalog, seed)` and use `advance()` through
`Stop::KnockedOut`. The five additional events per route consist of two
restorations, two selections and one Slot-In decision. `State::gauges`
exposes both gauges. Program-only `step()` returns `Stop::RequiresAdvance`
to keep the decision and inserted action in sequence.

### Round 13

`--r13` and the editor's 毒地示例 start with the [full decks](src/continuity.rs),
word E2EA and field 0. The host supplies no intermediate observations. After
the three program pairs, 239 rolls its attack with four draws and 200 uses
Charge Shot with three. The field consumes one draw, SP restoration consumes
none and the next selection takes eight. Chip damage persists across turns.

| Selection | Left path | Right path | Navi HP | Word after selection |
|---|---|---|---|---|
| 1 | 1/3/6 | 1/3/7 | 500 / 500 | B957 |
| 2 | 1/3/7 | 1/4/8 | 420 / 330 | 2F8F |
| 3 | 2/5/9 | 2/5/8 | 350 / 170 | 1DA5 |

The poison route stops at selection 3. The lava control and alternate blade
route stop at selection 2. These limits also apply to matching editor drafts.
Outside the neutral preview, other custom openings stop before Navi actions. General Navi scheduling
and precise frame timing remain open.

### Round 12

`--r12` models only the selected sockets of the
[round 12 route](https://github.com/masuexe/rockmanexe-reverse/blob/87f426a/docs/exegp/ROUND12-ACCEPTANCE.md).
Starting at E2EA, the program phase reaches 470 / 400 in five attempts. The
example then explicitly supplies the recorded post-Navi HP of 440 / 350 and
the six corresponding program HP values. Poison produces 420 / 330 and
program HP of [0, 110, 70] and [0, 0, 0]. The observation exists only in
the R12 example and tests. Custom runs never inject these values.

## Host contract

- `Battle::new` validates both decks, selects the two paths and initializes
  HP from the Navis. Indices are physical deck slots. All pairs use left/right order.
- Call `advance()` once per event. `Event` includes the action, draw count
  and both states with turn number, paths, spent sockets, HP, field and RNG.
  `Stop::SelectionLimit` marks the last verified selection. Use `step()`
  for the program phase alone. The host controls playback speed.
- Clone the battle to save a checkpoint. Replace it with the clone to resume
  from the same pending action. Only the clone includes unselected slot HP and the pending phase.
- A stop leaves the entire battle unchanged. The supported effects are
  documented in [the compatibility layer](../exegp-compat/README.md#checking-battle-hp-changes).
  Unknown effects and unverified lethal hits stop before the attempt.
  A rear attack can hit the Navi alone when the path has no living programs.
  For `Impact::All`, compare the three program HP pairs on the defending
  side to obtain each actual loss. Spent programs can still be damaged.
- `State::barriers` tracks protection in left/right order. `Impact::Barrier`
  activates protection and `Impact::Absorbed` spends it. For `Action::Navi`,
  `NaviOutcome` distinguishes `Hit`, `Miss` and `Absorbed`. `Impact::Multi(n)`
  reports the hit count for a single action. HP changes already include all hits.
- At `Stop::NaviActions`, a verifier can supply one post-Navi observation via
  `field_after_navis`. It validates both living Navis and losses to all selected
  programs atomically. The field tick ends this trace. The last program word
  cannot seed the following turn.

The library is independent of the playable game registry and replay format.

## Verification

```sh
cargo test --locked -p saito-gp-battle
# Also use SAITO_EXEGP_ROM and ../rockmanexe-reverse or ROCKMANEXE_REVERSE_DIR
cargo test --locked -p saito-gp-battle -- --include-ignored
```

The optional checks exercise all 71 supported catalog IDs on each field and
compare two continuous six-action paths with [A89J captures](https://github.com/masuexe/rockmanexe-reverse/blob/41d5f0b/docs/exegp/notes/elemental-programs.md).
They also compare 40 round 10 and 28 round 11 program traces and
the round 12 poison example. With `rockmanexe-reverse` at `d3fc3de` or a checkout
containing its round 13 fixtures, the tests also check 37 transitions across
the three routes against `docs/exegp/samples/round13/samples.json`.

With the [round 14 fixtures](https://github.com/masuexe/rockmanexe-reverse/blob/047974c/docs/exegp/notes/round14-mirror-predictor.md),
the mirror test checks all 24 transitions through frame 12660 against
`docs/exegp/samples/round14/samples.json`. Normal CI tests use a synthetic
catalog for all three seeds.

The R17 check compares all 901 transitions in 40 fights with the opening
decks, field and seed as the only simulation inputs. It reads
`docs/exegp/samples/round17/samples.json` from the knowledge base. If
`ROCKMANEXE_REVERSE_DIR` points to a separate checkout with R13/R14,
set `SAITO_EXEGP_R17_SAMPLES` to the R17 JSON file in the main checkout.

The R18 elemental check reads `docs/exegp/samples/round18/samples.json`
or `SAITO_EXEGP_R18_SAMPLES`. It verifies 39 fights through KO including
the word before and after each attack and the draw count. The Barrier
check compares another 1,029 events in 40 traces. Of those, 36 reach KO
and four stop at an unused shield's expiry. The recorder labels that
last draw `end`. The simulation continues with SP restoration.

The Slot-In checks read the four original traces (148 events) and the
sibling file `mixed-slots.json` (56 fights, 1,803 events). The latter
repeats the four controls and records selected paths and the attacking
record on KO. Both checks compare RNG, HP, SP and gauges through KO.

The R19 checks read `round19-barrier/samples.json` (12 natural routes,
532 events) and `round19-player/{natural,manual,holdout-natural}.json`
(29 routes, 1,017 events) under `docs/exegp/samples`. Set
`SAITO_EXEGP_R19_BARRIER` and `SAITO_EXEGP_R19_PLAYER` to the respective
sample directories if they live in separate checkouts. These tests
compare action boundaries through KO and omit forced memory edits.

The R20 check reads `round20-navis/samples.json` and `round20-swords/samples.json`
from `docs/exegp/samples` or the directory specified by `SAITO_EXEGP_R20`.
It checks 26 Navi fights (824 records) and 20 natural sword fights
(497 records) from the opening selection through KO or the turn-ten
decision, including the final draw count and SP changes.
The remaining 12 sword captures alter starting HP
and are excluded from the replay counts.

### Compare new openings with mGBA

The [R22 cases](tests/fixtures/exegp-r22.json) contain 36 openings. Each
entry has a unique `id`, a four-digit hexadecimal `seed` and two arrays
(`left`, `right`). Each array starts with the Navi ID followed by slots
1 through 9. Use 0 for empty slots. Field 0 and empty R/L are fixed.
The regular synthetic-catalog test checks all 18 sword positions, equal
SP, a ProtoMan follow-up and the total of 870 records including selections.

The [additional R22 cases](tests/fixtures/exegp-r22-special.json) cover
Muramasa, all four Variable Sword accuracy boundaries, mixed swords,
ties and Roll with Barrier on either or both sides. The 46 openings
produce 1,368 records, including 35 KOs and 11 turn-ten result boundaries.
In `roll-left-0-3F40` the last shield expires and the word changes from
`777D` to `5519`. The decision restores SP without another draw.

The [R23 cases](tests/fixtures/exegp-r23.json) cover eight timeouts
(407 records). Seed `0001` gives Roll full HP and an off-path destroyed
chip. The opponent wins with 450/500 HP and no broken chips. At `006F`
a shield expires before the lottery and the final word is `38AC`.

The [R24 openings](tests/fixtures/exegp-r24.json) cover 49 battles
(2,155 records, 36 KOs and 13 decisions). They include the accuracy
boundary of each sword branch against both defense values, simultaneous
shields and ProtoMan following a blocked hit or a miss.

The [R25 openings](tests/fixtures/exegp-r25.json) cover Roll against
200 in both orientations (82 battles, 3,478 records, 56 KOs and 26
decisions). They test sword accuracy against both defenses, tied actions,
healing through Barrier and damage taken before the next Muramasa.

The [R26 openings](tests/fixtures/exegp-r26.json) cover Roll against
ProtoMan (100 battles, 4,229 records, 51 KOs and 49 decisions). They
include the four combinations of rolls 93/94 and 86/87 with neither,
either or both shields active, plus spent and empty slots at each of
the three target positions.

The [R27 openings](tests/fixtures/exegp-r27.json) cover Roll and
ProtoMan mirrors (102 battles, 4,511 records, 42 KOs and 60 decisions).
The first 64 cross both initiative orders with all four shield layouts
and both sides of each accuracy cutoff. The other 38 include swords,
recovery and ProtoMan targeting spent and empty slots.

The [R28 openings](tests/fixtures/exegp-r28.json) cover 239 against
201 and 203 in both orientations (116 battles, 4,654 records, 84 KOs
and 32 decisions). They exercise both accuracy cutoffs for 239 with
four shield layouts, Muramasa rolls 86 and 87 against 239, and all
three spent or empty target positions for ProtoMan.

The [R29 openings](tests/fixtures/exegp-r29.json) cover 200 against
239 in both orientations and 239 mirrors (177 battles, 7,241 records,
130 KOs and 47 decisions). They check sword accuracy against Barrier,
independent speed ties, spent and empty targets, swords destroyed
before acting and turn-ten lotteries with and without shield expiry.

The [R30 openings](tests/fixtures/exegp-r30.json) cover 200 against
208–211 in both orientations (304 battles, 11,200 records, 282 KOs
and 22 decisions). They check both sides of the sword accuracy limits
where a miss is possible, targeting after a skipped accuracy draw,
elemental priority and damage to spent chips after Barrier breaks.

The [R31 openings](tests/fixtures/exegp-r31.json) cover all six pairs
of distinct elemental Navis in both orientations (414 battles,
12,899 records, 394 KOs and 20 decisions). They check sword accuracy
against Barrier, weakness and SP order, damage to spent chips and
Muramasa after earlier damage in the same turn.

The [R32 openings](tests/fixtures/exegp-r32.json) cover all four elemental
mirrors (300 battles, 12,508 records, 193 KOs and 107 decisions).
They include empty grids, all eight orders of the three separate ties
for Barrier, Variable Sword and the Navis, sword accuracy boundaries
and turn-ten lotteries with and without final shield expiry.

The [R33 openings](tests/fixtures/exegp-r33.json) cover Normal Navi
against 208–211 in both orientations (360 battles, 14,017 records,
264 KOs and 96 decisions). They test elemental priority, reply accuracy
with zero, one or two shields, swords on either grid and decisions
between Navis with different maximum HP.

The [R34 openings](tests/fixtures/exegp-r34.json) cover Roll against
208–211 in both orientations (440 battles, 19,527 records, 233 KOs
and 207 decisions). They check both sides of the accuracy cutoffs,
skipped draws, recovery after misses and blocked attacks, all four
Variable Sword branches and turn-ten HP loss after healing.

The [R35 openings](tests/fixtures/exegp-r35.json) cover ProtoMan
against 208–211 in both orientations (272 battles, 9,935 records,
228 KOs and 44 decisions). They check all three target positions
with spent or absent chips, accuracy boundaries, shields and swords.

The [R36 openings](tests/fixtures/exegp-r36.json) add 127 empty-grid
battles (3,892 records, 120 KOs and 7 decisions). Together with 29
earlier openings, 35 cases complete the 8 × 8 matrix at `E2EA`.
The remaining cases test accuracy cutoffs, skipped draws and all
four combinations of first and last initiative in a MegaMan mirror.

The [R37 openings](tests/fixtures/exegp-r37.json) cover MegaMan mirrors
with only R/L chips (150 battles, 5,692 records). All 49 supported
single-hit attacks hit through both manual R and automatic L in separate
controls. The remaining cases include all 15 nonempty socket layouts,
short entries, simultaneous insertions and lethal hits.

The [R38 openings](tests/fixtures/exegp-r38.json) extend [manual Slot-In
windows](https://github.com/masuexe/rockmanexe-reverse/blob/b927e1a/docs/exegp/notes/round38-slot-windows.md)
in MegaMan mirrors (37 battles, 1,364 records). They cover
reselection presses (including simultaneous checks at gauge 60 and 70),
chained second sockets right after player or opponent inserted attacks,
follow-ups after a simultaneous pair finishes, opponent short entries,
program grids and the turn-two shield probe.

The [R39 openings](tests/fixtures/exegp-r39.json) generalize [neutral R/L
Slot-In across all eight verified Navis](https://github.com/masuexe/rockmanexe-reverse/blob/6e96776/docs/exegp/notes/round39-all-navi-sockets.md)
(65 battles, 2,580 records, 35 KOs and 30 turn-ten decisions). They cover
all 7 non-MegaMan mirrors (automatic, simultaneous and post-selection
presses), 26 cross-Navi pairings in both orientations, Barrier and sword
(36–38) interactions with inserted attacks, and socket HP cleanup on
`Action::Restore` after a separate Barrier expiry.

The [R40 openings](tests/fixtures/exegp-r40.json) enable [all 23 elemental
single-hit attacks across all eight verified Navis](https://github.com/masuexe/rockmanexe-reverse/blob/6c61895/docs/exegp/notes/round40-elemental-programs.md)
(44 battles, 1,181 records, 42 KOs and 2 turn-ten decisions), covering
`1.0x`, `1.6x` same-element, `1.6x` weakness and `2.2x` combined scaling
in ordinary slots and manual/automatic R/L sockets alongside Barrier and
swords.

The [R41 openings](tests/fixtures/exegp-r41.json) enable [Recovery
(117–124) in ordinary slots and multi-hit attacks (51–54, 75–77) in both
ordinary slots and R/L sockets across all eight verified Navis](https://github.com/masuexe/rockmanexe-reverse/blob/5b5e082/docs/exegp/notes/round41-recovery-multihit.md)
(35 battles, 1,286 records, 29 KOs and 6 turn-ten decisions), covering
per-Navi max-HP clamping, Barrier preservation/absorption, Muramasa and
turn-ten `HpLost` interactions, single gauge increments and lethal
victory draws.

The [R42 openings](tests/fixtures/exegp-r42.json) enable [all seven
fields (0–6), field setters (184–190), elemental field clearing and Hole
Slot-In suppression](https://github.com/masuexe/rockmanexe-reverse/blob/78efd06/docs/exegp/notes/round42-fields.md)
(48 battles, 1,687 records, 42 KOs and 6 turn-ten decisions), covering
all 7 starting fields, all 7 field setters, `2.8x` chip and `2.2x` Navi
field stacking, Ice `-15` accuracy penalty, elemental clearing from
programs/sockets/Navis, Hole blocking (ordinary, Variable Sword, manual
R/L, AI suppression and R→L fallback), full R13 poison decks through KO,
and separate vs combined end-of-turn field settlement including turn-ten
decisions.

For a full comparison on Linux, set `SAITO_EXEGP_ROM` to the original
Japanese A89J image and `SAITO_EXEGP_TEST_SAVE` to the disposable R17 test
save. The [R20 recorder](https://github.com/masuexe/rockmanexe-reverse/blob/0fe2553/scripts/exegp_round20_navis.py)
requires libmgba 0.10.2 and a sibling `rockmanexe-reverse` checkout.
Pass `--reverse PATH` to override `ROCKMANEXE_REVERSE_DIR`. From the
workspace root, run the following commands.

```sh
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r22.json --out target/r22.json
python3 tools/exegp_compare.py --replay target/r22.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r22-special.json --out target/r22-special.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r23.json --out target/r23.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r24.json --out target/r24.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r25.json --out target/r25.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r26.json --out target/r26.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r27.json --out target/r27.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r28.json --out target/r28.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r29.json --out target/r29.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r30.json --out target/r30.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r31.json --out target/r31.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r32.json --out target/r32.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r33.json --out target/r33.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r34.json --out target/r34.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r35.json --out target/r35.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r36.json --out target/r36.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r37.json --out target/r37.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r38.json --out target/r38.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r39.json --out target/r39.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r40.json --out target/r40.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r41.json --out target/r41.json
python3 tools/exegp_compare.py --cases crates/saito-gp-battle/tests/fixtures/exegp-r42.json --out target/r42.json
```

Each opening lists a Navi and nine ordinary slots per side. Append R and L
in that order to specify sockets. Optional `"field": 0..6` sets the
starting stage (`0x0200B82D`, default `0`), and optional
`"presses": [[10176, "L"]]`
sends a one-frame player input on mGBA frame 10176. Use a separate
frame for each pulse, after an action has resolved. The recorder checks
that registration clears the player gauge without spending a draw, then
combines it with the next decision to match one `Battle::press` event.
An unobserved input or an intervening action fails the comparison.

The recorder uses fresh temporary copies of both inputs for each fight.
Omit `--out` for a temporary capture. Existing files are never overwritten.
Replay requires only the Japanese image and captured JSON in addition to
Python and the Rust toolchain. Rust uses the catalog, decks, seed and recorded button inputs.
It checks the opening records, selected paths, actors, HP and SP changes,
gauges, random words and draw counts through KO or the turn-ten decision.
New captures (`exegp-preview-2`) also check the winner and reason against
the result byte at 0x0200B814. Older captures lack that byte and still
support event comparison. Targets identify slots whose HP changed. A hit on an empty or
destroyed slot leaves no target in this recording format.
