//! Pure-Rust WonderSwan Color sound drivers and 4-channel wavetable/noise/sweep PSG synthesizer
//! for *Rockman EXE N1 Battle* and *Rockman EXE WS*.
//!
//! Renders stereo `f32` audio at [`OUT_RATE`] (`32768 Hz`), matching `m4a` and `sdat`,
//! while stepping the original sequencers at WonderSwan's Line-0 / VBlank frame rate
//! (`3_072_000 / (159 * 256) ≈ 75.4717 Hz`).

#![forbid(unsafe_code)]

pub mod bank;
pub mod driver;
mod psg;
pub mod rom;
mod ws_driver;

pub use bank::{SongId, SoundBank};
pub use driver::Driver;

/// Output sample rate in Hz (matches `m4a::OUT_RATE` and `sdat::OUT_RATE`).
pub const OUT_RATE: u32 = 32_768;

/// Host battle frame rate (GBA ~59.7275 Hz; matches `m4a::FPS`).
pub const FPS: f64 = 16_777_216.0 / 280_896.0;
