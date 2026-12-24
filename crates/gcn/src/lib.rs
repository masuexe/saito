//! Pure-Rust Nintendo GameCube audio reader and streaming DSP ADPCM / THP driver
//! for *Rockman EXE Transmission* / *Mega Man Network Transmission*.
//!
//! Designed for minimal I/O and memory footprint: opening an `.rvz`, `.iso`,
//! `.gcm`, Stored `.zip`, or compact `.gcnbgm` audio pack reads only disc
//! metadata (`boot.bin`, FST, and `main.dol` BGM table), and each track's
//! compressed DSP ADPCM or THP audio frames are read lazily on first playback
//! and decoded on the fly at [`OUT_RATE`] (`32768 Hz`).

#![forbid(unsafe_code)]

pub mod bank;
pub mod disc;
pub mod driver;
pub mod dsp;
pub mod pack;
pub mod thp;

pub use bank::{SongId, SoundBank, TrackInfo, TrackKind, TrackLoadState};
pub use disc::{OpenError, ReadSeek};
pub use driver::Driver;

/// Output sample rate in Hz (matches `m4a::OUT_RATE`, `sdat::OUT_RATE`, and `wsc::OUT_RATE`).
pub const OUT_RATE: u32 = 32_768;

/// Host battle frame rate (GBA ~59.7275 Hz; matches `m4a::FPS`).
pub const FPS: f64 = 16_777_216.0 / 280_896.0;

/// Song ID for the JP-only vocal Opening / Attract movie (`THPFiles/i20advtz.thp`).
pub const SONG_OPENING_VOCAL: u16 = 30;
/// Song ID for the Opening movie (`THPFiles/i21opnng.thp`).
pub const SONG_OPENING: u16 = 31;
/// Song ID for the Ending / Staff Roll movie (`THPFiles/i23sroll.thp`).
pub const SONG_ENDING: u16 = 32;
