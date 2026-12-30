# Saito Banner Letters

Per-generation Battle Network battle banner letters (`A` to `Z` and `!`) as sharp-cornered outline fonts, for the
enhanced mode's battle banners and custom screen `FINAL TURN` label. Each font is traced from its generation's ROM
banner graphics (`100` font units = `1` GBA pixel, `unitsPerEm = 1000`):

- `SaitoBannerExe1-Regular.otf`: EXE1 (12px tall, wide classic bold sans-serif).
- `SaitoBannerOss-Regular.otf`: Operate Shooting Star (12px tall, ultra-bold chunky square Star Force style).
- `SaitoBannerExe2-Regular.otf`: EXE2 (13px tall, narrow classic skeleton: symmetric peaked `A`, diagonal `M`/`N`,
  hooked `J`, diagonal-spine `S`).
- `SaitoBannerExe3-Regular.otf`: EXE3 (14px tall, narrow cyber-bevel with heavy 3px horizontal bars, chamfered
  `E`/`F`, asymmetric `V`, 3-tine `W`).
- `SaitoBannerExe4-Regular.otf`: EXE4 & EXE4.5 (byte-identical ROM table; 14px tall, sleek 2px horizontal bars,
  square `E`/`F`, deep-chamfer `D`, symmetric `V`, spiky-bottom `W`).
- `SaitoBannerLetters-Regular.otf`: EXE5 & EXE6 (byte-identical ROM table; 12px tall, sleek 2px bars, symmetric `V`).

Selected automatically from `HudLayout::banner_style`. Non-ASCII banners (e.g. Japanese/Chinese/Korean Program Advance)
and mixed-case labels fall back to the bundled display font automatically.

Part of saito, under the Mozilla Public License 2.0 (the repository's); the letters' designs are the games' own.
