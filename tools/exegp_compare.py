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
    if (not isinstance(values, list) or len(values) != 10
            or not all(type(i) is int for i in values)
            or not 200 <= values[0] <= 248 or not all(0 <= i <= 190 for i in values[1:])):
        raise ValueError("expected one Navi and nine ordinary slots")
    return [values[0], values[1:], [0, 0]]


def specs(path):
    cases = json.loads(path.read_text())
    if not isinstance(cases, list) or not cases:
        raise ValueError("expected a non-empty list of battles")
    names = set()
    for case in cases:
        if not isinstance(case, dict) or set(case) != {"id", "seed", "left", "right"}:
            raise ValueError("each battle needs exactly id, seed, left and right")
        name = case["id"]
        if not isinstance(name, str) or not name or name in names:
            raise ValueError(f"missing or duplicate id: {name}")
        names.add(name)
        seed = case["seed"]
        if not isinstance(seed, str) or not re.fullmatch(r"[0-9a-fA-F]{4}", seed):
            raise ValueError(f"{name}: expected a four-digit hexadecimal seed")
        yield dict(id=name, group="custom", seed=int(seed, 16),
                   left=deck(case["left"]), right=deck(case["right"]))


def capture_battle(task):
    # Read the result byte before releasing this battle's private core.
    import exegp_round20_navis as mgba

    rom, save, case = task
    mgba.dyn._quiet_stdout()
    with tempfile.TemporaryDirectory() as folder:
        image = shutil.copyfile(rom, Path(folder) / "test.gba")
        fixture = shutil.copyfile(save, Path(folder) / "test.sav")
        core = mgba.dyn.Core(str(image), str(fixture))
        mgba.opening(core, case["seed"])
        left, right = (mgba.side(*case[k]) for k in ("left", "right"))
        mgba.install(core, image.read_bytes(), left, right)
        # Shield-heavy turn-ten battles can exceed the R20 limit of 29,000 frames.
        row = mgba.capture(core, case["seed"], limit=55001)
        row.update(id=case["id"], group=case["group"], left=left, right=right)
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
