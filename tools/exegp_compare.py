#!/usr/bin/env python3
"""Capture natural A89J battles with mGBA and compare them with Battle::preview."""

import argparse
from concurrent.futures import ProcessPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
A89J = "6c3ac853d06b0fa70d9ac5a0705841ddb4f0e06cd246894e60bcb1cf824ef025"


def deck(values):
    if (not isinstance(values, list) or len(values) not in (10, 12)
            or not all(type(i) is int for i in values)
            or not 200 <= values[0] <= 248 or not all(0 <= i <= 190 for i in values[1:])):
        raise ValueError("expected one Navi, nine ordinary slots and optional R/L")
    return [values[0], values[1:10], values[10:] or [0, 0]]


def specs(path):
    cases = json.loads(path.read_text())
    if not isinstance(cases, list) or not cases:
        raise ValueError("expected a non-empty list of battles")
    names = set()
    for case in cases:
        if not isinstance(case, dict) or set(case) - {"presses", "field"} != {"id", "seed", "left", "right"}:
            raise ValueError("each battle needs id, seed, left, right and optional field/presses")
        name = case["id"]
        if not isinstance(name, str) or not name or name in names:
            raise ValueError(f"missing or duplicate id: {name}")
        names.add(name)
        seed = case["seed"]
        if not isinstance(seed, str) or not re.fullmatch(r"[0-9a-fA-F]{4}", seed):
            raise ValueError(f"{name}: expected a four-digit hexadecimal seed")
        field = case.get("field", 0)
        if type(field) is not int or not 0 <= field <= 6:
            raise ValueError(f"{name}: expected field 0..6")
        pressed = case.get("presses", [])
        if not isinstance(pressed, list):
            raise ValueError(f"{name}: expected a list of [frame, button] pairs")
        presses = {}
        for pulse in pressed:
            if not isinstance(pulse, list) or len(pulse) != 2:
                raise ValueError(f"{name}: expected [frame, button]")
            frame, key = pulse
            if type(frame) is not int or frame < 2420 or frame in presses or key not in ("R", "L"):
                raise ValueError(f"{name}: expected a unique battle frame and R or L")
            presses[frame] = key
        yield dict(id=name, group="custom", seed=int(seed, 16), field=field, presses=presses,
                   left=deck(case["left"]), right=deck(case["right"]))


def combine_presses(events, presses):
    # Battle.press reports registration and the later one-draw decision together.
    pending = presses.copy()
    combined = []
    stream = iter(events)
    for event in stream:
        key = pending.pop(event["frame"], None)
        if key is None:
            combined.append(event)
            continue
        if (event["draws"] or event["chip_hp"] or event["chip_sp"]
                or not event["gauge_before"][0]
                or event["gauge_after"] != [0, event["gauge_before"][1]]):
            raise ValueError(f"expected isolated {key} registration at {event['frame']}")
        decision = next(stream, None)
        if (not decision or decision["stage"] not in ("03000501", "03000504")
                or decision["draws"] != 1 or decision["gauge_before"] != event["gauge_after"]
                or decision["word_before"] != event["word_after"]):
            raise ValueError(f"missing player decision after frame {event['frame']}")
        combined.append(dict(decision, press=key, gauge_before=event["gauge_before"]))
    if pending:
        raise ValueError(f"unobserved player inputs: {pending}")
    return combined


def capture_battle(task):
    # Read the result byte before releasing this battle's private core.
    import exegp_round20_navis as mgba

    rom, save, case = task
    presses = case["presses"]

    class InputCore(mgba.dyn.Core):
        def set_keys(self, mask):
            if presses and (key := presses.get(self.frames() + 1)):
                mask |= mgba.dyn.KEY_MASKS[key]
            super().set_keys(mask)

    mgba.dyn._quiet_stdout()
    with tempfile.TemporaryDirectory() as folder:
        image = shutil.copyfile(rom, Path(folder) / "test.gba")
        fixture = shutil.copyfile(save, Path(folder) / "test.sav")
        core = InputCore(str(image), str(fixture))
        mgba.opening(core, case["seed"])
        left, right = (mgba.side(*case[k]) for k in ("left", "right"))
        mgba.install(core, image.read_bytes(), left, right)
        if case["field"]:
            core.w8(0x0200B82D, case["field"])
        # Shield-heavy turn-ten battles can exceed the R20 limit of 29,000 frames.
        row = mgba.capture(core, case["seed"], limit=55001)
        if presses:
            row["events"] = combine_presses(row["events"], presses)
        row.update(id=case["id"], group=case["group"], left=left, right=right,
                   end_field=core.r8(0x0200B82D))
        if case["field"]:
            row["field"] = case["field"]
        if row["events"][-1]["actor"] is None:
            row["result"] = core.r8(mgba.BLOCK + 4)
        return row


def capture(args, path):
    if not args.save or not args.save.is_file():
        raise ValueError("set --save or SAITO_EXEGP_TEST_SAVE to the R17 test fixture")
    scripts = args.reverse / "scripts"
    if not (scripts / "exegp_round20_navis.py").is_file():
        raise ValueError(f"missing R20 capture script under {scripts}")
    sys.dont_write_bytecode = True
    sys.path.insert(0, str(scripts))
    tasks = [(args.rom, args.save, case) for case in specs(args.cases)]
    with ProcessPoolExecutor(max_workers=args.workers) as pool:
        rows = list(pool.map(capture_battle, tasks))
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("x") as output:
        json.dump(dict(schema="exegp-preview-2", rom="A89J", field=0, runs=rows),
                  output, separators=(",", ":"))
    print(f"Captured {len(rows)} battles in {path}", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--cases", type=Path, help="JSON list of opening decks and seeds")
    source.add_argument("--replay", type=Path, help="compare an existing capture without mGBA")
    parser.add_argument("--out", type=Path, help="keep the capture in a new file")
    parser.add_argument("--workers", type=int, default=2)
    parser.add_argument("--rom", type=Path, default=os.getenv("SAITO_EXEGP_ROM"))
    parser.add_argument("--save", type=Path, default=os.getenv("SAITO_EXEGP_TEST_SAVE"))
    parser.add_argument("--reverse", type=Path, default=os.getenv(
        "ROCKMANEXE_REVERSE_DIR", ROOT.parent / "rockmanexe-reverse"))
    args = parser.parse_args()
    if args.replay and args.out:
        parser.error("--out requires --cases")
    if args.out and args.out.exists():
        parser.error(f"refusing to overwrite {args.out}")
    if args.workers < 1:
        parser.error("--workers must be positive")
    if not args.rom or hashlib.sha256(args.rom.read_bytes()).hexdigest() != A89J:
        parser.error("set --rom or SAITO_EXEGP_ROM to the original Japanese A89J image")
    with tempfile.TemporaryDirectory() as temp:
        path = args.replay or args.out or Path(temp) / "samples.json"
        if args.cases:
            capture(args, path)
        env = dict(os.environ, SAITO_EXEGP_ROM=str(args.rom.resolve()),
                   SAITO_EXEGP_CAPTURE=str(path.resolve()))
        result = subprocess.run([
            "cargo", "test", "--locked", "-p", "saito-gp-battle", "--test", "routes",
            "--", "--ignored", "--exact", "compare_captured_previews", "--nocapture",
        ], cwd=ROOT, env=env, stdout=subprocess.PIPE, text=True)
        print(result.stdout, end="")
        if result.returncode == 0 and not re.search(
                r"Matched [1-9]\d* battles, [1-9]\d* records", result.stdout):
            raise ValueError("Cargo did not report any compared battles")
        return result.returncode


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (ValueError, OSError) as error:
        sys.exit(str(error))
