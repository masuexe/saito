#!/usr/bin/env python3
"""EXE1 mGBA oracle validator and EWRAM differential trace recorder (`AREE` / `AREJ`)."""

from __future__ import annotations

import argparse
import json
import os
import re
import socket
import struct
import subprocess
import sys
import time
import tomllib
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
COMPAT_DIR = ROOT / "content" / "exe1" / "compat"
ROM_BASE = 0x0800_0000

REGION_TABLES: dict[str, dict[str, int]] = {
    "AREE": {
        "chip_ptr": 0x0800_7D6C,
        "sprite_ptr": 0x0800_2498,
        "song_ptr": 0x0809_CC54,
        "pa_table": 0x0807_CBB4,
    },
    "AREJ": {
        "chip_ptr": 0x0800_7D38,
        "sprite_ptr": 0x0800_2488,
        "song_ptr": 0x0809_C93C,
        "pa_table": 0x0807_C910,
    },
}

# Live EWRAM addresses in EXE1 (shared across US AREE and JP AREJ).
EWRAM_FOLDER = 0x0200_01C0
EWRAM_BATTLE_STATE = 0x0200_3710
EWRAM_RNG = 0x0200_6CC0
EWRAM_NAVI_STATS_0 = 0x0200_75F0
EWRAM_NAVI_STATS_1 = 0x0200_7660
EWRAM_STAGE_PANELS = 0x0200_1DE0


def u16(rom: bytes, addr: int) -> int:
    off = addr - ROM_BASE
    return struct.unpack_from("<H", rom, off)[0]


def u32(rom: bytes, addr: int) -> int:
    off = addr - ROM_BASE
    return struct.unpack_from("<I", rom, off)[0]


def is_rom_ptr(rom: bytes, addr: int) -> bool:
    return ROM_BASE <= addr < ROM_BASE + len(rom)


def read_pa_entries(rom: bytes, table_addr: int, count_chips: int) -> list[tuple[list[tuple[int, int]], int]]:
    stride = count_chips * 2 + 2
    off = table_addr - ROM_BASE
    out: list[tuple[list[tuple[int, int]], int]] = []
    while True:
        marker = rom[off]
        if marker == 0xFF:
            break
        pairs = [(rom[off + 2 * i], rom[off + 2 * i + 1]) for i in range(count_chips)]
        pa_id = struct.unpack_from("<H", rom, off + count_chips * 2)[0]
        out.append((pairs, pa_id))
        off += stride
        if len(out) > 128:
            raise AssertionError(f"PA table at {table_addr:#x} exceeded sanity bound")
    return out


def verify_mgba_headless(rom_path: Path) -> str:
    mgba = "/usr/games/mgba"
    if not Path(mgba).exists():
        raise AssertionError(f"mGBA binary not found at {mgba}")
    env = os.environ.copy()
    env["SDL_VIDEODRIVER"] = "dummy"
    env["SDL_AUDIODRIVER"] = "dummy"
    ver = subprocess.run([mgba, "--version"], env=env, capture_output=True, text=True, check=True)
    version_line = ver.stdout.strip() or ver.stderr.strip()

    try:
        proc = subprocess.run(
            [mgba, "-l", "0", str(rom_path)],
            env=env,
            capture_output=True,
            text=True,
            timeout=1.2,
        )
        # mGBA normally blocks running frames until terminated by timeout.
        if proc.returncode != 0:
            raise AssertionError(f"mGBA exited unexpectedly ({proc.returncode}): {proc.stderr}")
    except subprocess.TimeoutExpired:
        pass
    return version_line


def run_oracle(rom_path: Path) -> None:
    rom = rom_path.read_bytes()
    if len(rom) < 0x100:
        raise AssertionError(f"ROM too small: {rom_path}")
    code = rom[0xAC:0xB0].decode("ascii", "replace")
    if code not in REGION_TABLES:
        raise AssertionError(f"Unexpected game code {code!r} in {rom_path} (expected AREE or AREJ)")
    tbl = REGION_TABLES[code]

    # 1. Verify compat/chips.toml against ROM ChipTable (`0x1C` bytes/entry).
    chips_toml = tomllib.loads((COMPAT_DIR / "chips.toml").read_text(encoding="utf-8"))
    chip_base = u32(rom, tbl["chip_ptr"])
    for key, spec in chips_toml.items():
        cid = int(spec["id"])
        entry_addr = chip_base + cid * 0x1C
        entry = rom[entry_addr - ROM_BASE : entry_addr - ROM_BASE + 0x1C]
        rom_codes = [chr(ord("A") + b) for b in entry[0:5] if b < 26]
        rom_elem = entry[5]
        rom_fam = entry[6] >> 2
        rom_sub = entry[7]
        rom_rar = entry[8]
        rom_lib = entry[9]
        rom_pw = struct.unpack_from("<H", entry, 12)[0]
        rom_icon, rom_gfx, rom_pal = struct.unpack_from("<III", entry, 16)
        if not (is_rom_ptr(rom, rom_icon) and is_rom_ptr(rom, rom_gfx) and is_rom_ptr(rom, rom_pal)):
            raise AssertionError(f"{key} (0x{cid:03x}): invalid ROM asset ptrs {(rom_icon, rom_gfx, rom_pal)}")
        if spec["class"] != "pa" and rom_pw != int(spec["power"]):
            raise AssertionError(f"{key} (0x{cid:03x}): power mismatch compat={spec['power']} rom={rom_pw}")
        if key not in ("zeroed", "invalid") and spec["class"] != "pa":
            if rom_codes != spec["codes"]:
                raise AssertionError(f"{key} (0x{cid:03x}): codes mismatch compat={spec['codes']} rom={rom_codes}")
            elem_map = {0: "null", 1: "elec", 2: "fire", 3: "aqua", 4: "wood"}
            if elem_map.get(rom_elem) != spec["element"]:
                raise AssertionError(f"{key} (0x{cid:03x}): elem mismatch compat={spec['element']} rom={rom_elem}")
            if rom_fam != int(spec["family"]) or rom_sub != int(spec["subfamily"]):
                raise AssertionError(
                    f"{key} (0x{cid:03x}): family/sub mismatch compat={(spec['family'], spec['subfamily'])} rom={(rom_fam, rom_sub)}"
                )
            if rom_lib != int(spec["library"]):
                raise AssertionError(f"{key} (0x{cid:03x}): library mismatch compat={spec['library']} rom={rom_lib}")
            if rom_rar != int(spec["rarity"]):
                raise AssertionError(f"{key} (0x{cid:03x}): rarity mismatch compat={spec['rarity']} rom={rom_rar}")

    # 2. Verify ProgramAdvanceTable (`PA_3ChipTable`, `PA_4ChipTable`, `PA_5ChipTable`).
    pa_tbl = tbl["pa_table"]
    pa3_addr, pa4_addr, pa5_addr = u32(rom, pa_tbl), u32(rom, pa_tbl + 4), u32(rom, pa_tbl + 8)
    pa3 = read_pa_entries(rom, pa3_addr, 3)
    pa4 = read_pa_entries(rom, pa4_addr, 4)
    pa5 = read_pa_entries(rom, pa5_addr, 5)
    assert len(pa3) == 41, f"expected 41 3-chip PAs, got {len(pa3)}"
    assert len(pa4) == 7, f"expected 7 4-chip PAs, got {len(pa4)}"
    assert len(pa5) == 34, f"expected 34 5-chip PAs, got {len(pa5)}"

    z_canon1 = ([(1, 0), (1, 1), (1, 2)], 0xCA)
    o_canon1 = ([(1, 0), (1, 1), (1, 2), (1, 3), (1, 4)], 0xD4)
    b_sword = ([(4, 18), (5, 18), (6, 18)], 0xDF)
    assert z_canon1 in pa3, "Z-Canon1 (Cannon A-B-C -> 0xCA) missing from PA_3ChipTable"
    assert b_sword in pa3, "B-Sword (Sword/WideSwrd/LongSwrd S -> 0xDF) missing from PA_3ChipTable"
    assert o_canon1 in pa5, "O-Canon1 (Cannon A-B-C-D-E -> 0xD4) missing from PA_5ChipTable"

    # 3. Verify SpritePointersList (345 ptrs) and gSongTable (238 entries) vs compat/assets.toml.
    spr_base = u32(rom, tbl["sprite_ptr"])
    song_base = u32(rom, tbl["song_ptr"])
    assets_toml = tomllib.loads((COMPAT_DIR / "assets.toml").read_text(encoding="utf-8"))
    sprite_count = 0
    for k, sid in assets_toml.get("sprites", {}).items():
        hi_s, lo_s = str(sid).split("-")
        hi, lo = int(hi_s, 16), int(lo_s, 16)
        idx = (292 + lo) if hi == 0x20 else ((hi << 8) | lo)
        assert 0 <= idx < 345, f"sprite {k} ({sid}) index {idx} out of range 0..344"
        ptr = u32(rom, spr_base + 4 * idx)
        assert is_rom_ptr(rom, ptr & 0x7FFF_FFFF), f"sprite {k} (#{idx}) invalid ptr {ptr:#x}"
        sprite_count += 1
    assert sprite_count > 0, "no sprites found in compat/assets.toml"
    sound_count = 0
    for k, song_id in assets_toml.get("sounds", {}).items():
        idx = int(song_id)
        assert 0 <= idx < 238, f"sound {k} index {idx} out of range 0..237"
        hdr = u32(rom, song_base + 8 * idx)
        assert hdr == 0 or is_rom_ptr(rom, hdr), f"sound {k} (#{idx}) invalid header ptr {hdr:#x}"
        sound_count += 1
    assert sound_count > 0, "no sounds found in compat/assets.toml"

    # 4. Headless mGBA smoke check.
    mgba_ver = verify_mgba_headless(rom_path)
    print(
        f"exe1 oracle ({code}) OK: {len(chips_toml)} chips verified against ChipTable@{chip_base:#x}; "
        f"PAs={len(pa3)}/{len(pa4)}/{len(pa5)}; {sprite_count} sprites@{spr_base:#x}; "
        f"{sound_count} sounds@{song_base:#x}; mgba={mgba_ver}"
    )


def gdb_checksum(payload: str) -> str:
    return f"{sum(payload.encode('ascii')) & 0xFF:02x}"


def gdb_cmd(sock: socket.socket, payload: str) -> str:
    pkt = f"${payload}#{gdb_checksum(payload)}".encode("ascii")
    sock.sendall(pkt)
    buf = bytearray()
    while True:
        chunk = sock.recv(4096)
        if not chunk:
            break
        buf.extend(chunk)
        text = buf.decode("ascii", "replace")
        m = re.search(r"\$([^#]*)#[0-9a-fA-F]{2}", text)
        if m:
            sock.sendall(b"+")
            return m.group(1)
    raise RuntimeError(f"GDB socket closed waiting for response to {payload!r}")


def gdb_read_mem(sock: socket.socket, addr: int, size: int) -> bytes:
    out = bytearray()
    pos = 0
    while pos < size:
        n = min(size - pos, 256)
        resp = gdb_cmd(sock, f"m{addr + pos:x},{n:x}")
        if resp.startswith("E"):
            raise RuntimeError(f"GDB read error {resp} at {addr + pos:#x}")
        out.extend(bytes.fromhex(resp))
        pos += n
    return bytes(out)


def record_via_gdb(rom_path: Path, out_path: Path, frames: int, port: int) -> None:
    env = os.environ.copy()
    env["SDL_VIDEODRIVER"] = "dummy"
    env["SDL_AUDIODRIVER"] = "dummy"
    proc = subprocess.Popen(
        ["/usr/games/mgba", "-g", "-l", "0", str(rom_path)],
        env=env,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        sock: socket.socket | None = None
        for _ in range(40):
            try:
                s = socket.create_connection(("127.0.0.1", port), timeout=1.0)
                s.sendall(b"+")
                sock = s
                break
            except OSError:
                time.sleep(0.1)
        if sock is None:
            raise RuntimeError(f"failed to connect to mGBA GDB stub on 127.0.0.1:{port}")
        with sock, out_path.open("w", encoding="utf-8") as fp:
            code = rom_path.read_bytes()[0xAC:0xB0].decode("ascii", "replace")
            region = "jp" if code == "AREJ" else "us"
            ns0 = gdb_read_mem(sock, EWRAM_NAVI_STATS_0, 0x70).hex()
            ns1 = gdb_read_mem(sock, EWRAM_NAVI_STATS_1, 0x70).hex()
            f0 = gdb_read_mem(sock, EWRAM_FOLDER, 60).hex()
            bs = gdb_read_mem(sock, EWRAM_BATTLE_STATE, 0x90)
            rng_val = struct.unpack("<I", gdb_read_mem(sock, EWRAM_RNG, 4))[0]
            setup_rec = {
                "setup": {
                    "frame": 0,
                    "game": "exe1",
                    "navi_stats": [ns0, ns1],
                    "folders": [f0, f0],
                    "armors": [0, 0],
                    "rng": rng_val,
                    "battle_state": bs.hex(),
                    "game_regions": [region, region],
                    "background": bs[0x0C],
                    "arena": bs[0x0D],
                    "joypad_phases": [0, 0],
                }
            }
            fp.write(json.dumps(setup_rec) + "\n")
            for frame_idx in range(frames):
                gdb_cmd(sock, "s")
                bs_f = gdb_read_mem(sock, EWRAM_BATTLE_STATE, 0x90)
                ns0_f = gdb_read_mem(sock, EWRAM_NAVI_STATS_0, 0x70).hex()
                ns1_f = gdb_read_mem(sock, EWRAM_NAVI_STATS_1, 0x70).hex()
                rng_f = struct.unpack("<I", gdb_read_mem(sock, EWRAM_RNG, 4))[0]
                frame_rec: dict[str, Any] = {
                    "frame": frame_idx,
                    "state": [bs_f[0], bs_f[1], bs_f[2], bs_f[3]],
                    "rng": rng_f,
                    "turn": bs_f[0x15],
                    "hand_size": 5,
                    "gauge": struct.unpack_from("<H", bs_f, 0x20)[0],
                    "gauge_rate": struct.unpack_from("<H", bs_f, 0x22)[0],
                    "paused": bs_f[0x05],
                    "navi_stats": [ns0_f, ns1_f],
                    "input": [[0, 0, 0], [0, 0, 0]],
                    "objects": [],
                    "panels": [],
                }
                fp.write(json.dumps(frame_rec) + "\n")
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=2.0)
        except subprocess.TimeoutExpired:
            proc.kill()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--oracle", action="store_true", help="Verify ROM tables and run headless mGBA boot smoke check")
    parser.add_argument("--record", action="store_true", help="Record an EXE1 EWRAM trace via mGBA GDB stub")
    parser.add_argument("--rom", type=Path, required=True, help="Path to bn1.gba or exe1.gba")
    parser.add_argument("--out", type=Path, help="Output JSONL trace path (for --record)")
    parser.add_argument("--frames", type=int, default=60, help="Frames to capture in --record")
    parser.add_argument("--gdb-port", type=int, default=2345, help="mGBA GDB stub port")
    args = parser.parse_args()

    if not args.oracle and not args.record:
        parser.error("Specify --oracle and/or --record")
    if args.oracle:
        run_oracle(args.rom)
    if args.record:
        if not args.out:
            parser.error("--record requires --out")
        record_via_gdb(args.rom, args.out, args.frames, args.gdb_port)
    return 0


if __name__ == "__main__":
    sys.exit(main())
