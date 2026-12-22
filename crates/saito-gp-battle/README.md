# Battle Chip GP simulation

`saito-gp-battle` runs the verified opening program phase of a Japanese A89J
battle. The host supplies an [immutable catalog and two physical decks](../exegp-compat/README.md).
The library runs entirely in Rust and performs no file I/O. It has no window,
emulator, SRAM or Saito profile dependency.

## Run a trace

Point `SAITO_EXEGP_ROM` at your original Japanese image. From the workspace root,
run the [round 12 poison example](examples/r12) or supply two editor drafts.

```sh
cargo run --locked -p saito-gp-battle --example gp-trace -- --r12
cargo run --locked -p saito-gp-battle --example gp-trace -- left.gp.toml right.gp.toml E2EA 0
```

The final arguments are the hexadecimal word immediately before selection and
the initial field (0–6). The example reads these files without modifying them.
It prints a transition for every attempt, including misses and actions with
zero HP change. A custom run ends at the Navi boundary or reports the first
unverified attempt and exits with an error.

The built-in example models only the selected sockets of the
[round 12 route](https://github.com/masuexe/rockmanexe-reverse/blob/87f426a/docs/exegp/ROUND12-ACCEPTANCE.md).
Starting at E2EA, the program phase reaches 470 / 400 in five attempts. The
example then explicitly supplies the recorded post-Navi HP of 440 / 350 and
the six corresponding program HP values. Poison produces 420 / 330 and
program HP of [0, 110, 70] and [0, 0, 0]. The observation exists only in
the demo and tests. Custom runs never inject these values.

## Host contract

- `Battle::new` validates both decks, selects the two paths and initializes
  HP from the Navis. Indices are physical deck slots. All pairs use left/right order.
- Call `step()` once per action. Use `ProgramEvent` to display the actor,
  target, draw count, HP and field changes. The host controls playback speed.
  Events have no assumed frame duration.
- Clone the battle to save a checkpoint. Replace it with the clone to resume
  from the same pending action. The display state alone omits spent slots.
- A stop leaves the entire battle unchanged. The supported effects are
  documented in [the compatibility layer](../exegp-compat/README.md#checking-battle-hp-changes).
  An unknown effect, an unverified lethal hit or a missing chip target stops
  before the attempt.
- At `Stop::NaviActions`, a verifier can supply one post-Navi observation via
  `field_after_navis`. It validates both living Navis and losses to all selected
  programs atomically. The field tick ends this trace. The last program word
  cannot seed the following turn.

Navi scheduling, Charge Shot, Slot-In, cross-turn RNG and victory rules remain
open. The library is independent of the playable game registry and replay format.

## Verification

```sh
cargo test --locked -p saito-gp-battle
# Also use SAITO_EXEGP_ROM and ../rockmanexe-reverse or ROCKMANEXE_REVERSE_DIR
cargo test --locked -p saito-gp-battle -- --include-ignored
```

The optional checks compare 40 round 10 and 28 round 11 program traces and
the round 12 poison example. Only opening conditions enter the program phase.
