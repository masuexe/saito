# Saito Banner Letters

The Battle Network games' battle banner letters (`A` to `Z` and `!`, 6 by 12 pixels) as an outline font, for the
enhanced mode's banners and the custom screen's `FINAL TURN` label. Companion to Saito Banner Digits
(`../saito-banner-digits`), traced from the EXE5/EXE6 ROM's contiguous banner glyph table (`0x08711B80..0x08712280`
in EXE6 JP; byte-for-byte identical in EXE5) with sharp corners and 45-degree chamfers.

A glyph pixel is 100 units (`unitsPerEm = 1000`, `capHeight = 1200`), matching Saito Banner Digits' stroke weight
and cell grid (advance 800, face from 100 to 700; `!` advance 600 with face from 300 to 500 so banners ending in `!`
match the ROM's inked span). Non-ASCII banners (e.g. Japanese/Chinese/Korean Program Advance) and mixed-case labels
fall back to the bundled display font automatically.

Part of saito, under the Mozilla Public License 2.0 (the repository's); the letters' design is the games' own.
