#!/usr/bin/env python3
"""Headless 1P/2P replay mirror & render-asset check for any game using `saito-tool`."""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOOL_BIN = ROOT / "target" / "debug" / "saito-tool"
CAMERA_RE = re.compile(r"^frame (\d+): camera \((-?\d+), (-?\d+)\)$")
ACTOR_RE = re.compile(
    r"^frame (\d+): Actor\s+(\d+)\s+\S+\s+side (\d+)\s+at \((\-?\d+),\s*(\-?\d+)\)\s+ground (\-?\d+):"
)

DEFAULT_FRAMES = "10,120,300,340"
DEFAULT_KEYS = "120:ok,220-231:right,250:b,280:a"


def parse_frames(spec: str) -> list[int]:
    frames: list[int] = []
    for part in spec.split(","):
        part = part.strip()
        if not part:
            continue
        if "-" in part:
            lo, hi = part.split("-", 1)
            frames.extend(range(int(lo), int(hi) + 1))
        else:
            frames.append(int(part))
    if not frames:
        raise ValueError(f"Empty frame spec: {spec!r}")
    return frames


def detect_label(match_path: Path | None, replay_path: Path | None) -> str:
    if match_path is not None:
        try:
            data = tomllib.loads(match_path.read_text(encoding="utf-8"))
            game = data.get("game")
            if isinstance(game, str) and game:
                return game
        except Exception:
            pass
        return match_path.stem
    assert replay_path is not None
    return replay_path.stem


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
    cameras: dict[int, tuple[int, int]] = {}
    for line in stderr.splitlines():
        if camera := CAMERA_RE.match(line):
            cameras[int(camera[1])] = (int(camera[2]), int(camera[3]))
            continue
        if "left out:" in line or "no icon" in line or ("no sprite" in line and "engine/intro" not in line):
            if "no sprite" not in line or "Actor" in line:
                raise AssertionError(f"Render/asset problem in replay log: {line}")
        m = ACTOR_RE.match(line)
        if not m:
            continue
        frame, slot, side, x, y, ground = (int(m.group(i)) for i in range(1, 7))
        # project() mirrors the field first, then subtracts the camera offset.
        # Quake shifts both screens together. Custom can lower only one player's field.
        cx, cy = cameras.get(frame, (0, 0))
        by_frame.setdefault(frame, {})[(slot, side)] = (x + cx, y + cy, ground + cy)
    return by_frame


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    src = parser.add_mutually_exclusive_group()
    src.add_argument(
        "--match",
        type=Path,
        help="Match TOML path to record and replay (defaults to tools/fixtures/exe1_slice_match.toml)",
    )
    src.add_argument(
        "--replay",
        type=Path,
        help="Existing .saitoreplay file to mirror-check directly without re-recording",
    )
    parser.add_argument(
        "--roms",
        type=Path,
        default=Path(os.environ["SAITO_ROMS"]) if "SAITO_ROMS" in os.environ else None,
        help="Folder containing game ROMs (defaults to $SAITO_ROMS)",
    )
    parser.add_argument("--frames", default=DEFAULT_FRAMES, help=f"Frames to render and check (default: {DEFAULT_FRAMES})")
    parser.add_argument("--keys", default=DEFAULT_KEYS, help=f"Key script when recording --match (default: {DEFAULT_KEYS})")
    parser.add_argument("--opponent", default="attacks", help="Headless opponent mode when recording --match (default: attacks)")
    parser.add_argument(
        "--allow-y-diff-frames",
        default="120",
        help="Comma-separated frames where left/right Y/ground may differ (e.g. custom screen; default: 120)",
    )
    args = parser.parse_args()
    if args.roms is None:
        parser.error("Provide --roms DIR or set SAITO_ROMS")
    if args.match is None and args.replay is None:
        args.match = ROOT / "tools" / "fixtures" / "exe1_slice_match.toml"

    expected_frames = parse_frames(args.frames)
    allow_y_diff = set(parse_frames(args.allow_y_diff_frames)) if args.allow_y_diff_frames.strip() else set()
    label = detect_label(args.match, args.replay)

    tool = ensure_tool_binary()
    with tempfile.TemporaryDirectory(prefix=f"{label}_mirror_") as tmp_dir:
        tmp = Path(tmp_dir)
        left_out = tmp / "left"
        right_out = tmp / "right"

        if args.replay is not None:
            replay = args.replay
        else:
            replay = tmp / "slice.saitoreplay"
            rec_out = tmp / "rec"
            run_tool(
                tool,
                [
                    "--match",
                    str(args.match),
                    "--headless",
                    args.frames,
                    "--keys",
                    args.keys,
                    "--opponent",
                    args.opponent,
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
            ["--replay", str(replay), "--headless", args.frames, "--side", "left", "--objects", "--out", str(left_out)],
            args.roms,
        )
        right_res = run_tool(
            tool,
            ["--replay", str(replay), "--headless", args.frames, "--side", "right", "--objects", "--out", str(right_out)],
            args.roms,
        )

        for f in expected_frames:
            assert (left_out / f"frame_{f:05d}.png").exists(), f"Missing left PNG for frame {f}"
            assert (right_out / f"frame_{f:05d}.png").exists(), f"Missing right PNG for frame {f}"

        left_actors = parse_actors(left_res.stderr)
        right_actors = parse_actors(right_res.stderr)

        for f in expected_frames:
            assert f in left_actors and f in right_actors, f"Missing Actor objects on frame {f}"
            assert left_actors[f].keys() == right_actors[f].keys(), f"Actor mismatch on frame {f}"
            for key, (lx, ly, lg) in left_actors[f].items():
                rx, ry, rg = right_actors[f][key]
                assert lx + rx == 240, f"Frame {f} {key} non-mirrored X: left={lx}, right={rx}"
                if f not in allow_y_diff:
                    assert (ly, lg) == (ry, rg), f"Frame {f} {key} Y/ground mismatch: left={(ly, lg)} right={(ry, rg)}"

    print(
        f"{label} mirror check OK: {len(expected_frames)} frames ({args.frames}) replayed cleanly on both left and right "
        f"with exact field X mirror symmetry after camera offsets (left_x + right_x == 240)"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
