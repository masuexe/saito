#!/usr/bin/env python3
"""Headless EXE1 1P/2P replay mirror check using `saito-tool`."""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOOL_BIN = ROOT / "target" / "debug" / "saito-tool"
ACTOR_RE = re.compile(
    r"^frame (\d+): Actor\s+(\d+)\s+\S+\s+side (\d+)\s+at \((\-?\d+),\s*(\-?\d+)\)\s+ground (\-?\d+):"
)

FRAMES_SPEC = "10,120,300,340"
EXPECTED_FRAMES = [10, 120, 300, 340]
KEYS_SCRIPT = "120:ok,220-231:right,250:b,280:a"


def ensure_tool_binary() -> Path:
    if TOOL_BIN.exists():
        return TOOL_BIN
    env = os.environ.copy()
    env["PATH"] = f"{Path.home() / '.cargo' / 'bin'}:{env.get('PATH', '')}"
    subprocess.run(
        ["cargo", "build", "-p", "saito-tools", "--bin", "saito-tool"],
        cwd=ROOT,
        env=env,
        check=True,
    )
    return TOOL_BIN


def run_tool(tool: Path, args: list[str], roms: Path) -> subprocess.CompletedProcess[str]:
    env = os.environ.copy()
    env["SAITO_ENABLE_EXE1"] = "1"
    env["SAITO_ROMS"] = str(roms)
    proc = subprocess.run([str(tool), *args], cwd=ROOT, env=env, capture_output=True, text=True)
    if proc.returncode != 0:
        raise AssertionError(
            f"saito-tool failed ({proc.returncode}) on {' '.join(args)}:\n"
            f"STDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
        )
    return proc


def parse_actors(stderr: str) -> dict[int, dict[tuple[int, int], tuple[int, int, int]]]:
    by_frame: dict[int, dict[tuple[int, int], tuple[int, int, int]]] = {}
    for line in stderr.splitlines():
        if "left out:" in line or "no icon" in line or "no sprite" in line and "engine/intro" not in line:
            if "no sprite" not in line or "Actor" in line:
                raise AssertionError(f"Render/asset problem in replay log: {line}")
        m = ACTOR_RE.match(line)
        if not m:
            continue
        frame, slot, side, x, y, ground = (int(m.group(i)) for i in range(1, 7))
        by_frame.setdefault(frame, {})[(slot, side)] = (x, y, ground)
    return by_frame


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--roms",
        type=Path,
        default=Path(os.environ["SAITO_ROMS"]) if "SAITO_ROMS" in os.environ else None,
        help="Folder containing EXE1 ROMs (defaults to $SAITO_ROMS)",
    )
    parser.add_argument(
        "--match",
        type=Path,
        default=ROOT / "tools" / "fixtures" / "exe1_slice_match.toml",
        help="EXE1 match TOML path",
    )
    args = parser.parse_args()
    if args.roms is None:
        parser.error("Provide --roms DIR or set SAITO_ROMS")

    tool = ensure_tool_binary()
    with tempfile.TemporaryDirectory(prefix="exe1_mirror_") as tmp_dir:
        tmp = Path(tmp_dir)
        replay = tmp / "slice.saitoreplay"
        rec_out = tmp / "rec"
        left_out = tmp / "left"
        right_out = tmp / "right"

        run_tool(
            tool,
            [
                "--match",
                str(args.match),
                "--headless",
                FRAMES_SPEC,
                "--keys",
                KEYS_SCRIPT,
                "--opponent",
                "attacks",
                "--record",
                str(replay),
                "--out",
                str(rec_out),
            ],
            args.roms,
        )
        assert replay.exists() and replay.stat().st_size > 0, "Replay file not written"

        left_res = run_tool(
            tool,
            ["--replay", str(replay), "--headless", FRAMES_SPEC, "--side", "left", "--objects", "--out", str(left_out)],
            args.roms,
        )
        right_res = run_tool(
            tool,
            ["--replay", str(replay), "--headless", FRAMES_SPEC, "--side", "right", "--objects", "--out", str(right_out)],
            args.roms,
        )

        for f in EXPECTED_FRAMES:
            assert (left_out / f"frame_{f:05d}.png").exists(), f"Missing left PNG for frame {f}"
            assert (right_out / f"frame_{f:05d}.png").exists(), f"Missing right PNG for frame {f}"

        left_actors = parse_actors(left_res.stderr)
        right_actors = parse_actors(right_res.stderr)

        for f in EXPECTED_FRAMES:
            assert f in left_actors and f in right_actors, f"Missing Actor objects on frame {f}"
            assert left_actors[f].keys() == right_actors[f].keys(), f"Actor mismatch on frame {f}"
            for key, (lx, ly, lg) in left_actors[f].items():
                rx, ry, rg = right_actors[f][key]
                assert lx + rx == 240, f"Frame {f} {key} non-mirrored X: left={lx}, right={rx}"
                if f != 120:
                    # Frames 10 (intro) and 300/340 (active fight) share identical Y & ground on both sides.
                    assert (ly, lg) == (ry, rg), f"Frame {f} {key} Y/ground mismatch: left={(ly, lg)} right={(ry, rg)}"

    print(
        f"exe1 mirror check OK: {len(EXPECTED_FRAMES)} frames ({FRAMES_SPEC}) replayed cleanly on both left and right "
        f"with exact X mirror symmetry (left_x + right_x == 240)"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
