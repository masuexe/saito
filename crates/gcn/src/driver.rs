//! Streaming GameCube DSP ADPCM / THP audio driver for *Rockman EXE Transmission*.
//!
//! Renders stereo `f32` audio at [`crate::OUT_RATE`] (`32768 Hz`), decoding
//! 14-sample ADPCM frames on the fly with linear resampling, Pinch tempo/pitch
//! scaling, exact `main.dol` loop points, and O(1) `Clone` snapshots for
//! rollback netplay and replay seeking.

use std::sync::Arc;

use crate::bank::{SongId, SoundBank, TrackData};
use crate::dsp::{FRAME_BYTES, SAMPLES_PER_FRAME, decode_frame};
use crate::{FPS, OUT_RATE};

/// Master output loudness matching `sdat::Driver` (Nitro STRM) so Transmission
/// tracks sit evenly alongside EXE1–6, OSS, and EXEN1B.
const MASTER_GAIN: f32 = 0.65;

/// Streaming decoder cursor (cloned in O(1) for rollback/replay snapshots).
#[derive(Clone, Debug)]
struct StreamState {
    sample_rate: u32,
    num_samples: u32,
    volume: u8,
    /// Current decoded sample index inside the track (`cur_sample` position).
    sample_pos: u32,
    /// Next source sample index to decode (`next_sample` position).
    next_pos: u32,
    /// Fractional interpolation phase in `[0.0, 1.0)`.
    frac: f64,
    cur_sample: [f32; 2],
    next_sample: [f32; 2],
    /// Current 14-sample decoded frame cache (L & R).
    buf_l: [i16; SAMPLES_PER_FRAME],
    buf_r: [i16; SAMPLES_PER_FRAME],
    buf_idx: usize,
    buf_len: usize,
    /// Current ADPCM frame index (for DSP) or frame index within current THP packet.
    frame_idx: usize,
    /// Current THP packet index (unused for DSP tracks).
    packet_idx: usize,
    /// Samples remaining in the current THP packet.
    packet_rem: u32,
    /// Running DSP ADPCM predictor state (L & R).
    yn1_l: i16,
    yn2_l: i16,
    yn1_r: i16,
    yn2_r: i16,
    /// Captured DSP ADPCM predictor history immediately before `loop_frame` so every
    /// loop iteration decodes identically without DC drift or predictor accumulation.
    loop_yn1_l: i16,
    loop_yn2_l: i16,
    loop_yn1_r: i16,
    loop_yn2_r: i16,
    loop_state_captured: bool,
    /// True once `next_sample` reached the end of a non-looping track.
    eof_reached: bool,
    /// True once playback has output the final sample.
    finished: bool,
}

impl StreamState {
    fn new(track: &TrackData) -> Self {
        let (sample_rate, num_samples, volume, (yn1_l, yn2_l), (yn1_r, yn2_r), loop_at_zero) = match track {
            TrackData::DspStereo {
                sample_rate,
                num_samples,
                loop_frame,
                volume,
                left_init,
                right_init,
                ..
            } => (*sample_rate, *num_samples, *volume, *left_init, *right_init, *loop_frame == Some(0)),
            TrackData::ThpStereo {
                sample_rate,
                num_samples,
                volume,
                ..
            } => (*sample_rate, *num_samples, *volume, (0, 0), (0, 0), false),
        };

        let mut st = Self {
            sample_rate,
            num_samples,
            volume,
            sample_pos: 0,
            next_pos: 0,
            frac: 0.0,
            cur_sample: [0.0, 0.0],
            next_sample: [0.0, 0.0],
            buf_l: [0; SAMPLES_PER_FRAME],
            buf_r: [0; SAMPLES_PER_FRAME],
            buf_idx: 0,
            buf_len: 0,
            frame_idx: 0,
            packet_idx: 0,
            packet_rem: 0,
            yn1_l,
            yn2_l,
            yn1_r,
            yn2_r,
            loop_yn1_l: yn1_l,
            loop_yn2_l: yn2_l,
            loop_yn1_r: yn1_r,
            loop_yn2_r: yn2_r,
            loop_state_captured: loop_at_zero,
            eof_reached: false,
            finished: false,
        };
        if let Some(s0) = st.pull_sample(track) {
            st.cur_sample = s0;
            if let Some(s1) = st.pull_sample(track) {
                st.next_sample = s1;
            } else {
                st.next_sample = s0;
                st.eof_reached = true;
            }
        } else {
            st.finished = true;
        }
        st
    }

    fn pull_sample(&mut self, track: &TrackData) -> Option<[f32; 2]> {
        if self.buf_idx >= self.buf_len && !self.refill_frame(track) {
            return None;
        }
        let l = f32::from(self.buf_l[self.buf_idx]);
        let r = f32::from(self.buf_r[self.buf_idx]);
        self.buf_idx += 1;
        self.next_pos = self.next_pos.saturating_add(1);
        Some([l, r])
    }

    fn refill_frame(&mut self, track: &TrackData) -> bool {
        match track {
            TrackData::DspStereo {
                num_samples,
                loop_frame,
                left_coefs,
                right_coefs,
                left_adpcm,
                right_adpcm,
                ..
            } => {
                let max_frames = (left_adpcm.len() / FRAME_BYTES).min(right_adpcm.len() / FRAME_BYTES);
                if self.next_pos >= *num_samples || self.frame_idx >= max_frames {
                    let Some(lf) = *loop_frame else {
                        return false;
                    };
                    self.frame_idx = lf.min(max_frames.saturating_sub(1));
                    self.next_pos = (self.frame_idx * SAMPLES_PER_FRAME) as u32;
                    if self.loop_state_captured {
                        self.yn1_l = self.loop_yn1_l;
                        self.yn2_l = self.loop_yn2_l;
                        self.yn1_r = self.loop_yn1_r;
                        self.yn2_r = self.loop_yn2_r;
                    }
                }
                if let Some(lf) = *loop_frame
                    && !self.loop_state_captured
                    && self.frame_idx == lf.min(max_frames.saturating_sub(1))
                {
                    self.loop_yn1_l = self.yn1_l;
                    self.loop_yn2_l = self.yn2_l;
                    self.loop_yn1_r = self.yn1_r;
                    self.loop_yn2_r = self.yn2_r;
                    self.loop_state_captured = true;
                }
                let byte_off = self.frame_idx * FRAME_BYTES;
                let lf: &[u8; FRAME_BYTES] = left_adpcm[byte_off..byte_off + FRAME_BYTES].try_into().unwrap();
                let rf: &[u8; FRAME_BYTES] = right_adpcm[byte_off..byte_off + FRAME_BYTES].try_into().unwrap();
                decode_frame(lf, left_coefs, &mut self.yn1_l, &mut self.yn2_l, &mut self.buf_l);
                decode_frame(rf, right_coefs, &mut self.yn1_r, &mut self.yn2_r, &mut self.buf_r);
                self.frame_idx += 1;
                self.buf_idx = 0;
                let rem = (*num_samples).saturating_sub(self.next_pos) as usize;
                self.buf_len = rem.min(SAMPLES_PER_FRAME);
                self.buf_len > 0
            }
            TrackData::ThpStereo { packets, adpcm, .. } => {
                loop {
                    if self.packet_rem == 0 {
                        let Some(pkt) = packets.get(self.packet_idx) else {
                            return false;
                        };
                        self.yn1_l = pkt.yn1_l;
                        self.yn2_l = pkt.yn2_l;
                        self.yn1_r = pkt.yn1_r;
                        self.yn2_r = pkt.yn2_r;
                        self.frame_idx = 0;
                        self.packet_rem = pkt.num_samples;
                    }
                    let pkt = &packets[self.packet_idx];
                    let chan_frames = (pkt.chan_size as usize) / FRAME_BYTES;
                    if self.frame_idx >= chan_frames {
                        self.packet_idx += 1;
                        self.packet_rem = 0;
                        continue;
                    }
                    let l_off = pkt.adpcm_offset as usize + self.frame_idx * FRAME_BYTES;
                    let r_off = pkt.adpcm_offset as usize + pkt.chan_size as usize + self.frame_idx * FRAME_BYTES;
                    let lf: &[u8; FRAME_BYTES] = adpcm[l_off..l_off + FRAME_BYTES].try_into().unwrap();
                    let rf: &[u8; FRAME_BYTES] = adpcm[r_off..r_off + FRAME_BYTES].try_into().unwrap();
                    decode_frame(lf, &pkt.coefs_l, &mut self.yn1_l, &mut self.yn2_l, &mut self.buf_l);
                    decode_frame(rf, &pkt.coefs_r, &mut self.yn1_r, &mut self.yn2_r, &mut self.buf_r);
                    self.frame_idx += 1;
                    self.buf_idx = 0;
                    let take = (self.packet_rem as usize).min(SAMPLES_PER_FRAME);
                    self.packet_rem -= take as u32;
                    if self.packet_rem == 0 {
                        self.packet_idx += 1;
                    }
                    self.buf_len = take;
                    return take > 0;
                }
            }
        }
    }

    fn render(&mut self, track: &TrackData, speed: f64, ext_gain: f32, count: usize, out: &mut Vec<[f32; 2]>) -> bool {
        if self.finished {
            out.resize(out.len() + count, [0.0, 0.0]);
            return false;
        }
        let gain = ext_gain * f32::from(self.volume.min(127)) / (127.0 * 32_768.0);
        let step = (f64::from(self.sample_rate) * speed / f64::from(OUT_RATE)).clamp(0.05, 16.0);

        for i in 0..count {
            let f = self.frac as f32;
            let l = (self.cur_sample[0] + f * (self.next_sample[0] - self.cur_sample[0])) * gain;
            let r = (self.cur_sample[1] + f * (self.next_sample[1] - self.cur_sample[1])) * gain;
            out.push([l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0)]);

            self.frac += step;
            while self.frac >= 1.0 {
                self.frac -= 1.0;
                if self.eof_reached {
                    self.finished = true;
                    out.resize(out.len() + count - i - 1, [0.0, 0.0]);
                    return false;
                }
                self.cur_sample = self.next_sample;
                self.sample_pos = self.sample_pos.saturating_add(1);
                if self.sample_pos >= self.num_samples {
                    self.sample_pos = 0;
                }
                if let Some(s) = self.pull_sample(track) {
                    self.next_sample = s;
                } else {
                    self.eof_reached = true;
                }
            }
        }
        true
    }
}

/// GameCube streaming audio driver (one active BGM or OP/ED track at a time).
#[derive(Clone)]
pub struct Driver {
    bank: Arc<SoundBank>,
    song: Option<SongId>,
    track: Option<Arc<TrackData>>,
    state: Option<StreamState>,
    level: u16,
    volume: u16,
    tempo: u16,
    pitch: i16,
    frame_frac: f64,
    out: Vec<[f32; 2]>,
}

impl Driver {
    pub fn new(bank: Arc<SoundBank>) -> Self {
        Self {
            bank,
            song: None,
            track: None,
            state: None,
            level: 256,
            volume: 256,
            tempo: 0x100,
            pitch: 0,
            frame_frac: 0.0,
            out: Vec::new(),
        }
    }

    pub fn bank(&self) -> &Arc<SoundBank> {
        &self.bank
    }

    pub fn song(&self) -> Option<SongId> {
        self.song
    }

    pub fn is_playing(&self) -> bool {
        self.song.is_some()
    }

    pub fn start(&mut self, id: SongId) {
        self.stop_all();
        // Reset per-song controls while preserving the host music level (`self.level`),
        // matching `wsc::Driver::start` and `sdat::Driver::start`.
        self.volume = 256;
        self.tempo = 0x100;
        self.pitch = 0;
        let Some(track) = self.bank.load_track(id) else {
            return;
        };
        let state = StreamState::new(&track);
        self.song = Some(id);
        self.track = Some(track);
        self.state = Some(state);
    }

    pub fn stop_song(&mut self, id: SongId) {
        if self.song == Some(id) {
            self.stop_all();
        }
    }

    pub fn stop_all(&mut self) {
        self.song = None;
        self.track = None;
        self.state = None;
    }

    /// Host music volume (`0..=256`, `256` = full).
    pub fn set_level(&mut self, level: u16) {
        self.level = level.min(256);
    }

    /// In-battle cue volume (`0x100` = full, e.g. custom-screen ducking).
    pub fn set_volume(&mut self, volume: u16) {
        self.volume = volume.min(0x200);
    }

    /// Tempo control (`0x100` = normal, `0x11A` = Pinch).
    pub fn set_tempo(&mut self, tempo: u16) {
        self.tempo = tempo.clamp(0x40, 0x400);
    }

    /// Pitch control in 1/256 semitone (`0` = normal, `0x100` = +1 semitone).
    pub fn set_pitch(&mut self, pitch: i16) {
        self.pitch = pitch.clamp(-3072, 3072);
    }

    /// Render one GBA-rate frame (~549 stereo samples at 32768 Hz) into the internal buffer.
    pub fn step_frame(&mut self) {
        let exact = f64::from(OUT_RATE) / FPS + self.frame_frac;
        let count = exact.floor() as usize;
        self.frame_frac = exact - count as f64;
        self.out.clear();
        let mut buf = std::mem::take(&mut self.out);
        self.render_samples(count, &mut buf);
        self.out = buf;
    }

    /// Append the samples produced by [`step_frame`](Self::step_frame) to `out`.
    pub fn take_output(&mut self, out: &mut Vec<[f32; 2]>) {
        out.extend_from_slice(&self.out);
        self.out.clear();
    }

    /// Render exactly `count` stereo samples at 32768 Hz, appending them to `out`.
    pub fn render_samples(&mut self, count: usize, out: &mut Vec<[f32; 2]>) {
        out.reserve(count);
        let (Some(track), Some(state)) = (&self.track, &mut self.state) else {
            out.resize(out.len() + count, [0.0, 0.0]);
            return;
        };
        let ext_gain = MASTER_GAIN
            * (f32::from(self.volume) / 256.0)
            * (f32::from(self.level) / 256.0);
        let speed = (f64::from(self.tempo) / 256.0) * 2.0_f64.powf(f64::from(self.pitch) / (12.0 * 256.0));
        if !state.render(track, speed, ext_gain, count, out) {
            self.stop_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::synthetic_dsp_bytes;

    fn test_bank() -> Arc<SoundBank> {
        let mut coefs = [0i16; 16];
        coefs[0] = 2048; // c1 = 1.0
        // 2 frames = 28 samples: frame 0 rises to +4096, frame 1 drops back.
        let frames = [
            [0x09, 0x11, 0x11, 0x11, 0x11, 0x00, 0x00, 0x00],
            [0x09, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x00],
        ];
        let dsp = synthetic_dsp_bytes(32_000, &frames, coefs);
        let loop_track = TrackData::from_dsp_pair(&dsp, &dsp, 120, true, 0).unwrap();
        let oneshot_track = TrackData::from_dsp_pair(&dsp, &dsp, 120, false, 0).unwrap();
        Arc::new(SoundBank::from_tracks(
            *b"GREJ08",
            [(SongId(0), loop_track), (SongId(1), oneshot_track)],
        ))
    }

    #[test]
    fn looping_track_renders_nonzero_and_clones_deterministically() {
        let bank = test_bank();
        let mut a = Driver::new(bank);
        a.start(SongId(0));
        let mut first = Vec::new();
        a.render_samples(64, &mut first);
        assert!(a.is_playing());
        assert!(first.iter().any(|s| s[0].abs() > 0.01));

        let mut b = a.clone();
        let (mut out_a, mut out_b) = (Vec::new(), Vec::new());
        a.render_samples(256, &mut out_a);
        b.render_samples(256, &mut out_b);
        assert_eq!(out_a, out_b);
    }

    #[test]
    fn oneshot_track_finishes_cleanly() {
        let bank = test_bank();
        let mut d = Driver::new(bank);
        d.start(SongId(1));
        assert!(d.is_playing());
        let mut out = Vec::new();
        d.render_samples(128, &mut out);
        assert!(!d.is_playing());
        assert_eq!(d.song(), None);
        assert!(out.iter().any(|s| s[0].abs() > 0.01));
        assert_eq!(*out.last().unwrap(), [0.0, 0.0]);
    }

    #[test]
    fn dsp_loop_restores_predictor_history_without_drift() {
        let mut coefs = [0i16; 16];
        coefs[0] = 2048; // c1 = 1.0 (pure integrator: without reset, every loop accumulates!)
        let frames = [[0x09, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]];
        let dsp = synthetic_dsp_bytes(OUT_RATE, &frames, coefs);
        let track = TrackData::from_dsp_pair(&dsp, &dsp, 127, true, 0).unwrap();
        let bank = Arc::new(SoundBank::from_tracks(*b"GREJ08", [(SongId(0), track)]));
        let mut d = Driver::new(bank);
        d.start(SongId(0));
        let mut out = Vec::new();
        d.render_samples(SAMPLES_PER_FRAME * 3, &mut out);
        assert_eq!(out[0], out[SAMPLES_PER_FRAME], "loop pass 2 must match pass 1 bit-for-bit");
        assert_eq!(out[0], out[SAMPLES_PER_FRAME * 2], "loop pass 3 must match pass 1 bit-for-bit");
    }

    #[test]
    fn start_resets_per_song_controls_but_keeps_host_level() {
        let bank = test_bank();
        let mut d = Driver::new(bank.clone());
        d.set_level(128);
        d.start(SongId(0));
        d.set_tempo(0x11A);
        d.set_pitch(0x100);
        d.set_volume(64);
        d.start(SongId(0));

        let mut fresh = Driver::new(bank);
        fresh.set_level(128);
        fresh.start(SongId(0));

        let (mut a, mut b) = (Vec::new(), Vec::new());
        d.render_samples(64, &mut a);
        fresh.render_samples(64, &mut b);
        assert_eq!(a, b);
    }
}
