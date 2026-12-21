"""Run the four DSH samples and the held-out swap against disposable A89J copies."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import exegp_dyn as dyn

SAMPLES = Path(dyn.__file__).resolve().parents[1] / "docs/exegp/samples/round4/samples.json"
SLOTS = 0x0200746E
RECORDS = 0x0200B83C


def check(actual, expected, label):
    if actual != expected:
        raise ValueError(f"{label} expected {expected!r}, got {actual!r}")


def capture(rom, save, initial, edits):
    core = dyn.Core(rom, save)
    core.run(200)
    check(core.record(), dyn.REPLAY_START, "initial scene")
    for button, hold, scene in dyn.REPLAY_STEPS:
        core.press(button, hold)
        check(core.record(), scene, button)
    core.run(dyn.REPLAY_WAIT[1])
    check(core.record(), dyn.REPLAY_WAIT[0], "wait")
    for _ in range(18):
        core.press("A")
    check(list(core.ebytes(SLOTS, 12)), initial, "deck before setup")
    for slot, entry in edits.items():
        core.w8(SLOTS + slot, entry)
    for button in ("B", "A", "A"):
        core.press(button)
    core.run(841)
    check(core.ebytes(0x0200B810, 4).hex(), "03000117", "battle entry")

    # The first 11 records preserve deck order, including holes and R/L.
    records = []
    catalog = rom.read_bytes()
    for index in range(11):
        raw = core.ebytes(RECORDS + 12 * index, 12)
        entry = edits.get(index + 1, initial[index + 1])
        if entry == 255:
            check(raw, bytes(12), f"empty record {index}")
        else:
            chip = core.r8(0x02007480 + 4 * entry)
            check(raw[0], chip, f"record {index} chip")
            offset = 0x2A1AE0 + 16 * chip
            check(raw[2:8], catalog[offset:offset + 6], f"record {index} HP/SP/AP")
        records.append(raw[0])

    def hp():
        return [core.r16(0x0200B832), core.r16(0x0200B8C2)]

    previous = hp()
    check(previous, [500, 500], "initial HP")
    events = []
    for press in range(310):
        core.press("A")
        current = hp()
        if current != previous:
            events.append(dict(press=press, hp=current, left_delta=current[0] - previous[0],
                               right_delta=current[1] - previous[1]))
            previous = current
    return records, events


def main():
    samples = json.loads(SAMPLES.read_text(encoding="utf-8"))
    check(samples["schema"], "exegp-round4-sample-v1", "schema")
    cases = {case["sample_id"]: case for case in samples["samples"]}
    initial = cases["R4-S01"]["deck_slot_bytes"]
    # Entry indices from the research save. R4-S03 changes both positions.
    variants = {"R4-S01": {}, "R4-S02": {1: 6}, "R4-S03": {1: 6, 3: 0},
                "R4-S04": {1: 255}, "R4-B01": {2: 1, 4: 4}}
    rom_data = Path(os.environ["SAITO_EXEGP_ROM"]).read_bytes()
    save_data = Path(os.environ["SAITO_EXEGP_TEST_SAVE"]).read_bytes()
    say = dyn._quiet_stdout()
    for name, edits in variants.items():
        with tempfile.TemporaryDirectory() as folder:
            rom, save = Path(folder) / "copy.gba", Path(folder) / "copy.sav"
            rom.write_bytes(rom_data)
            save.write_bytes(save_data)
            records, events = capture(rom, save, initial, edits)
            if rom.read_bytes() != rom_data or save.read_bytes() != save_data:
                raise ValueError(f"{name} input copy changed")
            if name in ("R4-S01", "R4-B01"):
                trace = Path(folder) / "trace.json"
                trace.write_text(json.dumps(dict(schema="exegp-r4-replay-v1", entry="natural",
                                                 sample_id=name, player_records=records,
                                                 hp_events=events)), encoding="utf-8")
                subprocess.run(["cargo", "run", "--quiet", "--locked", "-p", "exegp-compat",
                                "--example", "battle", "--", str(trace)], check=True,
                               stdout=sys.stderr)
            else:
                expected = cases[name]["hp_events"]
                check(len(events), len(expected), name)
                for i, (actual, reference) in enumerate(zip(events, expected)):
                    check(actual, reference, f"{name} HP event {i}")
                say(f"{name} matched {len(events)} recorded HP changes")


if __name__ == "__main__":
    main()
