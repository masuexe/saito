//! Real-time WonderSwan Color sound driver and 4-channel wavetable/noise PSG synthesizer.
//!
//! Faithfully executes the *Rockman EXE N1 Battle* sound driver (`0x3E95:0000`) at
//! WonderSwan's native Line-0 frame rate (`3_072_000 / 40_704 ≈ 75.4717 Hz`) and renders
//! cycle-averaged (box-filtered) stereo `f32` audio at [`crate::OUT_RATE`] (`32768 Hz`).

use crate::OUT_RATE;
use crate::bank::{SongId, SoundBank, read_i16};
use std::sync::Arc;

/// WonderSwan master audio clock (Hz).
const WS_CLOCK: f64 = 3_072_000.0;
/// WonderSwan master clocks per 32768 Hz output sample (`3_072_000 / 32_768 = 93.75` exact).
const WS_CYCLES_PER_SAMPLE: f64 = WS_CLOCK / OUT_RATE as f64;
/// WonderSwan Line-0 frame interrupt rate (Hz): `3_072_000 / (159 * 256) ≈ 75.471698 Hz`.
const DRIVER_TICK_RATE: f64 = WS_CLOCK / (159.0 * 256.0);
/// Driver ticks per output sample at normal tempo (`0x100`).
const DRIVER_TICKS_PER_SAMPLE: f64 = DRIVER_TICK_RATE / OUT_RATE as f64;

/// GBA host frame cycles (matching `m4a` and `sdat`: `280_896 / 512 = 548.625` samples/frame).
const FRAME_CYCLES: u32 = 280_896;
const CYCLES_PER_SAMPLE: u32 = 512;

/// WonderSwan Channel 4 15-bit LFSR feedback tap bit indices for modes `0..=7`.
const NOISE_TAPS: [u8; 8] = [14, 10, 13, 4, 8, 6, 9, 11];

/// First-order DC blocker pole (~20 Hz cutoff at 32768 Hz), modeling WonderSwan's AC-coupled output.
const DC_BLOCK_R: f32 = 0.996;

/// Master loudness calibration scalar so WSC BGM sits evenly alongside GBA `m4a` and NDS `sdat`
/// (`~0.11..0.19` RMS, peaks safely under `0.85`).
const MASTER_GAIN: f32 = 0.78;

// Channel status flags matching `0x07(%si)` in `0x3E95:0000`.
const FLAG_STOPPED: u16 = 0x0001;
const FLAG_MASKED: u16 = 0x0002;
const FLAG_TIE: u16 = 0x0004;
const FLAG_DIRTY_PITCH: u16 = 0x0008;
const FLAG_DIRTY_WAVE: u16 = 0x0010;
const FLAG_DIRTY_VOL: u16 = 0x0020;
const FLAG_DIRTY_NOISE: u16 = 0x0080;
const FLAG_MUTED: u16 = 0x0100;

/// One of the 8 sequencer voice channels (`0..4` = priority/SFX/drum, `4..8` = BGM).
#[derive(Clone, Debug)]
struct Voice {
    duration: u8,
    pc: usize,
    in_drum_blob: bool,
    transpose: i8,
    detune: i16,
    gate: u8,
    flags: u16,
    call_ret: usize,
    venv_id: usize,
    venv_step: usize,
    venv_cnt: u8,
    base_vol: u8,
    cur_vol: u8,
    pan_atten: u8,
    penv_id: usize,
    penv_step: usize,
    penv_cnt: u8,
    base_pitch: u16,
    pitch_mod: i16,
    rep_start: usize,
    rep_cnt: u16,
    wave_id: usize,
    noise_mode: u8,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            duration: 0,
            pc: 0,
            in_drum_blob: false,
            transpose: 0,
            detune: 0,
            gate: 0,
            flags: FLAG_STOPPED,
            call_ret: 0,
            venv_id: 0,
            venv_step: 0,
            venv_cnt: 0,
            base_vol: 0,
            cur_vol: 0,
            pan_atten: 0,
            penv_id: 0,
            penv_step: 0,
            penv_cnt: 0,
            base_pitch: 0,
            pitch_mod: 0,
            rep_start: 0,
            rep_cnt: 0,
            wave_id: 0,
            noise_mode: 0,
        }
    }
}

/// Drum control track (`cmd 9`, RAM `0x130..0x13C`).
#[derive(Clone, Debug)]
struct DrumTrack {
    pc: usize,
    duration: u8,
    call_ret: usize,
    transpose: i8,
    stopped: bool,
    rep_start: usize,
    rep_cnt: u8,
}

impl Default for DrumTrack {
    fn default() -> Self {
        Self {
            pc: 0,
            duration: 0,
            call_ret: 0,
            transpose: 0,
            stopped: true,
            rep_start: 0,
            rep_cnt: 0,
        }
    }
}

/// One WonderSwan hardware PSG channel (`0..4`).
#[derive(Clone, Debug)]
struct HwChannel {
    wave: [u8; 16],
    /// 11-bit hardware period register (`0..=2047`).
    period: u16,
    /// Left volume (`0..=15`) from high nibble of port `0x88 + ch`.
    vol_l: u8,
    /// Right volume (`0..=15`) from low nibble of port `0x88 + ch`.
    vol_r: u8,
    /// Current 32-sample wavetable index (`0..32`).
    sample_idx: u8,
    /// Remaining WonderSwan master clocks until the next sample/LFSR step.
    clock_rem: f64,
}

impl Default for HwChannel {
    fn default() -> Self {
        Self {
            wave: [0; 16],
            period: 0,
            vol_l: 0,
            vol_r: 0,
            sample_idx: 0,
            clock_rem: 0.0,
        }
    }
}

/// Pure-Rust *Rockman EXE N1 Battle* WonderSwan Color audio driver.
#[derive(Clone)]
pub struct Driver {
    bank: Arc<SoundBank>,
    voices: [Voice; 8],
    drum_track: DrumTrack,
    hw: [HwChannel; 4],
    /// Port `0x90` bit 7: Channel 4 noise mode enable.
    ch4_noise_enable: bool,
    /// Port `0x8E` bits 0..=2: LFSR tap index (`0..=7`).
    noise_tap: u8,
    /// Channel 4 15-bit LFSR shift register.
    lfsr: u16,
    /// Currently playing song ID (`None` when stopped).
    song: Option<SongId>,
    /// Tempo scale in 8.8 fixed point (`0x100` = 1.0x).
    tempo: u16,
    /// Pitch shift in 1/256 semitone (`0x100` = +1 semitone).
    pitch: i16,
    /// Dynamic music volume control in 8.8 fixed point (`0x100` = full, e.g. custom screen ducking).
    volume: u16,
    /// Host music volume slider in 8.8 fixed point (`0x100` = full).
    level: u16,
    /// Fractional sequencer tick accumulator.
    tick_acc: f64,
    /// Fractional GBA host frame cycle remainder (matching `sdat::Driver`).
    frame_rem: u32,
    /// First-order stereo DC blocker state `(prev_in, prev_out)` per side.
    dc_in: [f32; 2],
    dc_out: [f32; 2],
    /// Buffered stereo samples produced by [`Self::step_frame`].
    out_buf: Vec<[f32; 2]>,
}

impl Driver {
    pub fn new(bank: Arc<SoundBank>) -> Self {
        let mut drv = Self {
            bank,
            voices: std::array::from_fn(|_| Voice::default()),
            drum_track: DrumTrack::default(),
            hw: std::array::from_fn(|_| HwChannel::default()),
            ch4_noise_enable: false,
            noise_tap: 0,
            lfsr: 0,
            song: None,
            tempo: 0x100,
            pitch: 0,
            volume: 0x100,
            level: 0x100,
            tick_acc: 0.0,
            frame_rem: 0,
            dc_in: [0.0; 2],
            dc_out: [0.0; 2],
            out_buf: Vec::new(),
        };
        drv.reset_hw();
        drv
    }

    pub fn bank(&self) -> &Arc<SoundBank> {
        &self.bank
    }

    /// Currently active song ID, or `None` if stopped/finished.
    pub fn song(&self) -> Option<SongId> {
        self.is_playing().then_some(self.song).flatten()
    }

    /// Whether any voice channel or the drum control track is still active.
    pub fn is_playing(&self) -> bool {
        !self.drum_track.stopped || self.voices.iter().any(|v| v.flags & FLAG_STOPPED == 0)
    }

    /// Start playing song `id` from its beginning.
    /// Resets per-song dynamic controls (`tempo`, `pitch`, `volume`) while preserving host `level`.
    pub fn start(&mut self, id: SongId) {
        self.stop_all();
        self.tempo = 0x100;
        self.pitch = 0;
        self.volume = 0x100;
        let Some(song) = self.bank.song(id) else {
            return;
        };
        let tracks = song.tracks.clone();
        self.load_tracks(&tracks, false);
        self.song = Some(id);
        // Step tick 0 immediately so initial registers/waveforms are latched cleanly.
        self.step_driver_tick();
    }

    /// Stop only if `id` is the song currently playing.
    pub fn stop_song(&mut self, id: SongId) {
        if self.song == Some(id) {
            self.stop_all();
        }
    }

    /// Stop all channels and silence the hardware PSG.
    pub fn stop_all(&mut self) {
        for v in &mut self.voices {
            *v = Voice::default();
        }
        self.drum_track = DrumTrack::default();
        self.song = None;
        self.tick_acc = 0.0;
        self.reset_hw();
    }

    /// Set tempo multiplier (`0x100` = normal speed).
    pub fn set_tempo(&mut self, tempo: u16) {
        self.tempo = tempo.max(1);
    }

    /// Set pitch offset in `1/256` semitone (`0x100` = +1 semitone).
    pub fn set_pitch(&mut self, pitch: i16) {
        self.pitch = pitch;
    }

    /// Set dynamic track volume (`0x100` = full).
    pub fn set_volume(&mut self, volume: u16) {
        self.volume = volume;
    }

    /// Set host music level slider (`0..=256`).
    pub fn set_level(&mut self, level: u16) {
        self.level = level.min(256);
    }

    /// Advance one GBA battle frame (`~548.625` samples at 32768 Hz) into the internal buffer.
    pub fn step_frame(&mut self) {
        let total = self.frame_rem + FRAME_CYCLES;
        let samples = (total / CYCLES_PER_SAMPLE) as usize;
        self.frame_rem = total % CYCLES_PER_SAMPLE;
        let mut buf = std::mem::take(&mut self.out_buf);
        buf.clear();
        self.render_samples(samples, &mut buf);
        self.out_buf = buf;
    }

    /// Append samples rendered by [`Self::step_frame`] into `out`.
    pub fn take_output(&mut self, out: &mut Vec<[f32; 2]>) {
        out.extend_from_slice(&self.out_buf);
        self.out_buf.clear();
    }

    /// Render `count` stereo samples at `32768 Hz` directly into `out`.
    pub fn render_samples(&mut self, count: usize, out: &mut Vec<[f32; 2]>) {
        out.reserve(count);
        let tempo_scale = f64::from(self.tempo) / 256.0;
        let tick_step = DRIVER_TICKS_PER_SAMPLE * tempo_scale;
        let pitch_scale = if self.pitch == 0 {
            1.0
        } else {
            2.0_f64.powf(f64::from(self.pitch) / 3072.0)
        };
        let gain = MASTER_GAIN * (f32::from(self.volume) / 256.0) * (f32::from(self.level) / 256.0);

        for _ in 0..count {
            self.tick_acc += tick_step;
            while self.tick_acc >= 1.0 {
                self.tick_acc -= 1.0;
                if self.is_playing() {
                    self.step_driver_tick();
                } else {
                    self.song = None;
                }
            }

            let mut sum_l = 0.0f32;
            let mut sum_r = 0.0f32;
            for ch_idx in 0..4 {
                let is_noise = ch_idx == 3 && self.ch4_noise_enable;
                let (avg, vl, vr) = self.sample_hw_channel(ch_idx, is_noise, pitch_scale);
                // Hardware channel output is unsigned 4-bit sample (0..15) * 4-bit volume (0..15) -> 0..225.
                // Center each active channel around 7.5 before summing so silent channels contribute 0
                // and unmuted channels stay smooth; DC blocker removes any residual asymmetric wave DC.
                if vl != 0 || vr != 0 {
                    let centered = (avg - 7.5) / (7.5 * 15.0 * 4.0);
                    sum_l += centered * f32::from(vl);
                    sum_r += centered * f32::from(vr);
                }
            }

            let l = self.dc_block(0, sum_l) * gain;
            let r = self.dc_block(1, sum_r) * gain;
            out.push([l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0)]);
        }
    }

    fn reset_hw(&mut self) {
        let default_wave = self.bank.waveforms.first().copied().unwrap_or([0; 16]);
        for ch in &mut self.hw {
            *ch = HwChannel { wave: default_wave, ..HwChannel::default() };
        }
        self.ch4_noise_enable = false;
        self.noise_tap = 0;
        self.lfsr = 0;
    }

    #[inline]
    fn dc_block(&mut self, side: usize, x: f32) -> f32 {
        let y = x - self.dc_in[side] + DC_BLOCK_R * self.dc_out[side];
        self.dc_in[side] = x;
        self.dc_out[side] = y;
        y
    }

    /// Cycle-averaged (box-filtered) sample of hardware channel `ch_idx` over one 32768 Hz period (`93.75` clocks).
    fn sample_hw_channel(&mut self, ch_idx: usize, is_noise: bool, pitch_scale: f64) -> (f32, u8, u8) {
        let vl = self.hw[ch_idx].vol_l;
        let vr = self.hw[ch_idx].vol_r;
        let period_div = f64::from(2048u16.saturating_sub(self.hw[ch_idx].period & 0x07FF).max(1));
        // Keep Channel 4 white noise unshifted under Pinch so drums stay crisp while tonal voices shift.
        let step_clocks = if is_noise { period_div } else { (period_div / pitch_scale).max(1.0) };

        let mut remaining = WS_CYCLES_PER_SAMPLE;
        let mut accum = 0.0f64;

        while remaining > 0.0 {
            let cur_val = if is_noise {
                if self.lfsr & 1 != 0 { 15.0 } else { 0.0 }
            } else {
                let idx = usize::from(self.hw[ch_idx].sample_idx & 31);
                let byte = self.hw[ch_idx].wave[idx >> 1];
                let nibble = if idx & 1 == 0 { byte & 0x0F } else { byte >> 4 };
                f64::from(nibble)
            };

            let to_next = self.hw[ch_idx].clock_rem;
            if to_next <= 0.0 {
                // Step oscillator immediately.
                if is_noise {
                    self.clock_lfsr();
                } else {
                    self.hw[ch_idx].sample_idx = (self.hw[ch_idx].sample_idx + 1) & 31;
                }
                self.hw[ch_idx].clock_rem += step_clocks;
                continue;
            }

            let dt = remaining.min(to_next);
            accum += cur_val * dt;
            remaining -= dt;
            self.hw[ch_idx].clock_rem -= dt;

            if self.hw[ch_idx].clock_rem <= 1e-9 {
                if is_noise {
                    self.clock_lfsr();
                } else {
                    self.hw[ch_idx].sample_idx = (self.hw[ch_idx].sample_idx + 1) & 31;
                }
                self.hw[ch_idx].clock_rem += step_clocks;
            }
        }

        ((accum / WS_CYCLES_PER_SAMPLE) as f32, vl, vr)
    }

    #[inline]
    fn clock_lfsr(&mut self) {
        let tap = NOISE_TAPS[(self.noise_tap & 7) as usize];
        let feedback = (1 ^ (self.lfsr >> 7) ^ (self.lfsr >> tap)) & 1;
        self.lfsr = ((self.lfsr << 1) | feedback) & 0x7FFF;
    }

    // ---- Sequencer (faithful port of 0x3E95:0000 / 0x0141) -------------------------------------

    fn load_tracks(&mut self, tracks: &[(u8, usize)], from_drum: bool) {
        for &(cmd, start) in tracks {
            match cmd {
                1..=4 => {
                    let ch = usize::from(cmd - 1);
                    self.voices[ch + 4].flags |= FLAG_MASKED;
                    self.init_voice(ch, start, from_drum);
                }
                5..=8 => {
                    let ch = usize::from(cmd - 1);
                    self.init_voice(ch, start, from_drum);
                }
                9 => {
                    self.drum_track = DrumTrack {
                        pc: start,
                        duration: 0,
                        call_ret: 0,
                        transpose: 0,
                        stopped: false,
                        rep_start: 0,
                        rep_cnt: 0,
                    };
                }
                _ => {}
            }
        }
    }

    fn init_voice(&mut self, idx: usize, start: usize, from_drum: bool) {
        let v = &mut self.voices[idx];
        // `0x0050`: if triggered by drum track, do not preempt a non-drum active SFX on channels 0..3.
        if from_drum && (v.flags & FLAG_MASKED == 0) && (v.flags & FLAG_STOPPED == 0) {
            return;
        }
        v.pc = start;
        v.in_drum_blob = from_drum;
        v.duration = 0;
        v.flags &= !(FLAG_STOPPED | FLAG_TIE);
        v.flags |= FLAG_DIRTY_WAVE;
        v.gate = 0;
        v.transpose = 0;
        v.venv_cnt = 0;
        v.base_vol = 0;
        v.cur_vol = 0;
        v.penv_cnt = 0;
        v.base_pitch = 0;
        v.pitch_mod = 0;
        v.detune = 0;
        v.pan_atten = 0;
        v.noise_mode = 0;
        v.wave_id = 0;
        v.rep_start = 0;
        v.rep_cnt = 0;
        if from_drum {
            v.flags |= FLAG_MASKED;
        } else {
            v.flags &= !FLAG_MASKED;
        }
    }

    /// Execute one driver tick (`0x3E95:0141`).
    fn step_driver_tick(&mut self) {
        // 1. Drum control track (`0x03AA`).
        self.step_drum_track();

        // 2. Priority / SFX / drum channels `0..4`.
        for idx in 0..4 {
            if self.voices[idx].flags & FLAG_STOPPED != 0 {
                continue;
            }
            if self.voices[idx].duration == 0 {
                self.fetch_voice_events(idx);
            }
            if self.voices[idx].flags & FLAG_STOPPED == 0 {
                self.update_voice_envelopes(idx);
            }
            self.write_hw(idx, idx);
        }

        // 3. BGM channels `4..8`.
        for hw_ch in 0..4 {
            let idx = hw_ch + 4;
            if self.voices[idx].flags & FLAG_STOPPED != 0 {
                continue;
            }
            if self.voices[idx].duration == 0 {
                if (self.voices[idx].flags & FLAG_MASKED != 0)
                    && (self.voices[hw_ch].flags & FLAG_STOPPED != 0)
                {
                    // `0x0237`: reclaim hardware channel (reload noise, waveform, clear mask).
                    self.voices[idx].flags = 0x00D0;
                }
                self.fetch_voice_events(idx);
            }
            if self.voices[idx].flags & FLAG_STOPPED == 0 {
                self.update_voice_envelopes(idx);
                if self.voices[idx].flags & FLAG_MASKED != 0 {
                    continue;
                }
            }
            self.write_hw(idx, hw_ch);
        }
    }

    fn step_drum_track(&mut self) {
        if self.drum_track.stopped {
            return;
        }
        if self.drum_track.duration != 0 {
            self.drum_track.duration -= 1;
            return;
        }
        let bank = self.bank.clone();
        let blob = &bank.song_blob;
        let mut pc = self.drum_track.pc;

        for _ in 0..256 {
            let Some(&b) = blob.get(pc) else {
                self.drum_track.stopped = true;
                return;
            };
            pc += 1;
            if b <= 0x7F {
                if b <= 0x5F {
                    let note_idx = usize::from(b.wrapping_add(self.drum_track.transpose as u8));
                    if let Some(&drum_id) = bank.drum_map.get(note_idx)
                        && let Some(drum_song) = bank.drum(drum_id)
                    {
                        self.load_tracks(&drum_song.tracks, true);
                    }
                }
                let dur = blob.get(pc).copied().unwrap_or(0);
                pc += 1;
                self.drum_track.pc = pc;
                self.drum_track.duration = dur.wrapping_sub(1);
                return;
            }
            match b {
                0xF0 => {
                    let Some(rel) = read_i16(blob, pc) else {
                        self.drum_track.stopped = true;
                        return;
                    };
                    pc = (pc + 2).wrapping_add_signed(rel as isize);
                }
                0xF1 => {
                    let Some(rel) = read_i16(blob, pc) else {
                        self.drum_track.stopped = true;
                        return;
                    };
                    self.drum_track.call_ret = pc + 2;
                    pc = (pc + 2).wrapping_add_signed(rel as isize);
                }
                0xF2 => pc = self.drum_track.call_ret,
                0xF3 => self.drum_track.rep_start = pc,
                0xF4 => {
                    let cnt = blob.get(pc).copied().unwrap_or(1);
                    pc += 1;
                    if self.drum_track.rep_cnt == 0 {
                        self.drum_track.rep_cnt = cnt;
                    }
                    self.drum_track.rep_cnt = self.drum_track.rep_cnt.wrapping_sub(1);
                    if self.drum_track.rep_cnt != 0 {
                        pc = self.drum_track.rep_start;
                    }
                }
                0xF8 => {}
                0xF9 => {
                    let arg = blob.get(pc).copied().unwrap_or(0) as i8;
                    pc += 1;
                    if arg == 0 {
                        self.drum_track.transpose = 0;
                    } else {
                        self.drum_track.transpose = self.drum_track.transpose.wrapping_add(arg);
                    }
                }
                0xFD => pc += 1,
                _ => {
                    self.drum_track.stopped = true;
                    return;
                }
            }
        }
        self.drum_track.pc = pc;
    }

    fn fetch_voice_events(&mut self, idx: usize) {
        let bank = self.bank.clone();
        let v = &mut self.voices[idx];
        let blob: &[u8] = if v.in_drum_blob { &bank.drum_blob } else { &bank.song_blob };
        let mut pc = v.pc;

        for _ in 0..256 {
            let Some(&b) = blob.get(pc) else {
                v.flags |= FLAG_STOPPED | FLAG_DIRTY_VOL;
                v.base_vol = 0;
                v.cur_vol = 0;
                return;
            };
            pc += 1;
            if b <= 0x7F {
                let dur = blob.get(pc).copied().unwrap_or(0);
                pc += 1;
                v.duration = dur;
                if b > 0x5F {
                    // Rest -> key-off (`0x04E2`).
                    v.cur_vol = 0;
                    v.flags |= FLAG_DIRTY_VOL | FLAG_MUTED;
                } else {
                    let note = usize::from(b.wrapping_add(v.transpose as u8));
                    let table_pitch = bank.pitch_table.get(note).copied().unwrap_or(0);
                    v.base_pitch = table_pitch.wrapping_add_signed(v.detune);
                    v.flags |= FLAG_DIRTY_VOL | FLAG_DIRTY_PITCH;
                    if v.flags & FLAG_TIE == 0 {
                        v.flags &= !FLAG_MUTED;
                        v.venv_step = 0;
                        v.venv_cnt = 0;
                        v.penv_step = 0;
                        v.penv_cnt = 0;
                    }
                    v.flags &= !FLAG_TIE;
                    if blob.get(pc) == Some(&0xF8) {
                        v.flags |= FLAG_TIE;
                        pc += 1;
                    }
                }
                v.pc = pc;
                return;
            }

            match b {
                0xEF => {
                    v.noise_mode = blob.get(pc).copied().unwrap_or(0);
                    pc += 1;
                    v.flags |= FLAG_DIRTY_NOISE;
                }
                0xF0 => {
                    let Some(rel) = read_i16(blob, pc) else {
                        v.flags |= FLAG_STOPPED | FLAG_DIRTY_VOL;
                        v.base_vol = 0;
                        v.cur_vol = 0;
                        return;
                    };
                    pc = (pc + 2).wrapping_add_signed(rel as isize);
                }
                0xF1 => {
                    let Some(rel) = read_i16(blob, pc) else {
                        v.flags |= FLAG_STOPPED | FLAG_DIRTY_VOL;
                        v.base_vol = 0;
                        v.cur_vol = 0;
                        return;
                    };
                    v.call_ret = pc + 2;
                    pc = (pc + 2).wrapping_add_signed(rel as isize);
                }
                0xF2 => pc = v.call_ret,
                0xF3 => v.rep_start = pc,
                0xF4 => {
                    let cnt = blob.get(pc).copied().unwrap_or(1);
                    pc += 1;
                    if v.rep_cnt == 0 {
                        v.rep_cnt = u16::from(cnt);
                    }
                    v.rep_cnt = v.rep_cnt.wrapping_sub(1);
                    if v.rep_cnt != 0 {
                        pc = v.rep_start;
                    }
                }
                0xF5 => {
                    v.flags |= FLAG_DIRTY_WAVE;
                    v.penv_id = usize::from(blob.get(pc).copied().unwrap_or(0));
                    pc += 1;
                }
                0xF6 => {
                    v.flags |= FLAG_DIRTY_WAVE;
                    v.wave_id = usize::from(blob.get(pc).copied().unwrap_or(0));
                    pc += 1;
                }
                0xF7 => {
                    v.venv_id = usize::from(blob.get(pc).copied().unwrap_or(0));
                    pc += 1;
                }
                0xF8 => {}
                0xF9 => {
                    let arg = blob.get(pc).copied().unwrap_or(0) as i8;
                    pc += 1;
                    if arg == 0 {
                        v.transpose = 0;
                    } else {
                        v.transpose = v.transpose.wrapping_add(arg);
                    }
                }
                0xFA => {
                    let arg = blob.get(pc).copied().unwrap_or(0) as i8;
                    pc += 1;
                    v.detune = i16::from(arg);
                }
                0xFB => {
                    let pan = blob.get(pc).copied().unwrap_or(0) as i8;
                    pc += 1;
                    let table_idx = (i32::from(pan).clamp(-16, 15) + 16) as usize;
                    v.pan_atten = bank.pan_table[table_idx];
                    v.flags |= FLAG_DIRTY_VOL;
                }
                0xFC => {
                    v.gate = blob.get(pc).copied().unwrap_or(0);
                    pc += 1;
                }
                0xFD => {
                    v.base_vol = blob.get(pc).copied().unwrap_or(0);
                    pc += 1;
                }
                0xFE | 0xFF => {
                    v.flags |= FLAG_STOPPED | FLAG_DIRTY_VOL;
                    v.base_vol = 0;
                    v.cur_vol = 0;
                    v.pc = pc;
                    return;
                }
                _ => {
                    v.flags |= FLAG_STOPPED | FLAG_DIRTY_VOL;
                    v.base_vol = 0;
                    v.cur_vol = 0;
                    return;
                }
            }
        }
        v.pc = pc;
    }

    /// Update gate, volume envelope, and pitch envelope (`0x04BF`).
    fn update_voice_envelopes(&mut self, idx: usize) {
        let bank = self.bank.clone();
        let v = &mut self.voices[idx];

        if v.duration == v.gate && (v.flags & FLAG_TIE == 0) {
            v.cur_vol = 0;
            v.flags |= FLAG_DIRTY_VOL | FLAG_MUTED;
        } else if v.flags & FLAG_MUTED == 0 {
            // Volume envelope (`0x07F3`).
            if v.venv_cnt != 0 {
                v.venv_cnt -= 1;
            } else if let Some(env) = bank.volume_envelopes.get(v.venv_id)
                && let Some(&(cnt, atten)) = env.steps.get(v.venv_step)
            {
                v.flags |= FLAG_DIRTY_VOL;
                v.venv_cnt = cnt;
                v.cur_vol = v.base_vol.saturating_sub(atten);
                v.venv_step += 1;
            }

            // Pitch envelope (`0x0768`).
            if v.penv_cnt != 0 {
                v.penv_cnt -= 1;
            } else if let Some(env) = bank.pitch_envelopes.get(v.penv_id) {
                if v.penv_step >= env.steps.len()
                    && let Some(loop_idx) = env.loop_to
                {
                    v.penv_step = loop_idx;
                }
                if let Some(&(cnt, offset)) = env.steps.get(v.penv_step) {
                    v.penv_cnt = cnt;
                    v.pitch_mod = offset;
                    v.penv_step += 1;
                }
                v.flags |= FLAG_DIRTY_PITCH;
            }
        }

        v.duration = v.duration.wrapping_sub(1);
    }

    /// Flush dirty channel state to WonderSwan PSG hardware registers (`0x065D`).
    fn write_hw(&mut self, voice_idx: usize, hw_ch: usize) {
        let flags = self.voices[voice_idx].flags;

        if flags & FLAG_DIRTY_NOISE != 0 {
            self.voices[voice_idx].flags &= !FLAG_DIRTY_NOISE;
            if hw_ch == 3 {
                let mode = self.voices[voice_idx].noise_mode;
                if mode == 0 {
                    self.ch4_noise_enable = false;
                } else {
                    self.ch4_noise_enable = true;
                    self.noise_tap = mode.wrapping_sub(1) & 0x07;
                    // `0x0711`: `or al, 0x30; out 0x8e, al` -> enables and resets 15-bit LFSR.
                    self.lfsr = 0;
                }
            }
        }

        if flags & FLAG_DIRTY_WAVE != 0 {
            self.voices[voice_idx].flags &= !FLAG_DIRTY_WAVE;
            let wave_id = self.voices[voice_idx].wave_id;
            if let Some(&wave) = self.bank.waveforms.get(wave_id) {
                self.hw[hw_ch].wave = wave;
            }
        }

        if flags & FLAG_DIRTY_PITCH != 0 {
            self.voices[voice_idx].flags &= !FLAG_DIRTY_PITCH;
            let v = &self.voices[voice_idx];
            let pitch = v.base_pitch.wrapping_add_signed(v.pitch_mod) & 0x07FF;
            self.hw[hw_ch].period = pitch;
        }

        if flags & FLAG_DIRTY_VOL != 0 {
            self.voices[voice_idx].flags &= !FLAG_DIRTY_VOL;
            let cur_vol = self.voices[voice_idx].cur_vol;
            let pan = self.voices[voice_idx].pan_atten;
            let r_att = pan & 0x0F;
            let l_att = pan >> 4;
            let vol_r = cur_vol.saturating_sub(r_att).min(15);
            let vol_l = (cur_vol & 0x0F).saturating_sub(l_att).min(15);
            self.hw[hw_ch].vol_l = vol_l;
            self.hw[hw_ch].vol_r = vol_r;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bank::{PitchEnvelope, Song, VolumeEnvelope};

    fn minimal_bank(track_data: Vec<u8>) -> Arc<SoundBank> {
        let mut pitch_table = [0u16; 96];
        // A4-ish period (2048 - 215 = 1833 -> ~446 Hz)
        pitch_table[45] = 0x0729;
        let looping = crate::bank::track_is_looping(&track_data, 5, 0);
        Arc::new(SoundBank {
            pitch_table,
            drum_map: [0; 48],
            waveforms: vec![[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0]],
            pitch_envelopes: vec![PitchEnvelope { steps: vec![(1, 0)], loop_to: None }],
            volume_envelopes: vec![VolumeEnvelope { steps: vec![(1, 0)] }],
            pan_table: [0; 32],
            drum_blob: Vec::new(),
            drums: Vec::new(),
            song_blob: track_data,
            songs: vec![Some(Song { tracks: vec![(5, 0)], looping })],
        })
    }

    #[test]
    fn renders_audible_square_and_stops_on_end() {
        // Set wave 0, venv 0, penv 0, vol 12, play note 45 for 20 ticks, end (0xFF).
        let bank = minimal_bank(vec![0xF6, 0, 0xF7, 0, 0xF5, 0, 0xFD, 12, 45, 20, 0xFF]);
        assert!(!bank.song(SongId(0)).unwrap().is_looping());
        let mut drv = Driver::new(bank);
        drv.start(SongId(0));
        assert!(drv.is_playing());

        let mut samples = Vec::new();
        drv.render_samples(4096, &mut samples);
        let peak = samples.iter().fold(0.0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()));
        assert!(peak > 0.05, "expected audible output, peak={peak}");

        // Render past 20 ticks (~0.27s = ~8800 samples) -> song should stop cleanly.
        samples.clear();
        drv.render_samples(16_384, &mut samples);
        assert!(!drv.is_playing(), "non-looping track should have stopped");
        assert_eq!(drv.song(), None);
    }

    #[test]
    fn clone_snapshot_is_sample_identical() {
        // Looping 1-note track.
        let bank = minimal_bank(vec![0xF6, 0, 0xF7, 0, 0xF5, 0, 0xFD, 10, 45, 12, 0xF0, 0xFB, 0xFF]);
        assert!(bank.song(SongId(0)).unwrap().is_looping());
        let mut drv = Driver::new(bank);
        drv.start(SongId(0));
        let mut warmup = Vec::new();
        drv.render_samples(2048, &mut warmup);

        let mut snap = drv.clone();
        let (mut a, mut b) = (Vec::new(), Vec::new());
        drv.render_samples(4096, &mut a);
        snap.render_samples(4096, &mut b);
        assert_eq!(a, b);
    }

    #[test]
    fn pinch_pitch_and_tempo_change_output() {
        let bank = minimal_bank(vec![0xF6, 0, 0xF7, 0, 0xF5, 0, 0xFD, 10, 45, 12, 0xF0, 0xFB, 0xFF]);
        let mut normal = Driver::new(bank.clone());
        let mut pinched = Driver::new(bank);
        normal.start(SongId(0));
        pinched.start(SongId(0));
        pinched.set_pitch(0x100);
        pinched.set_tempo(0x11A);

        let (mut a, mut b) = (Vec::new(), Vec::new());
        normal.render_samples(4096, &mut a);
        pinched.render_samples(4096, &mut b);
        assert_ne!(a, b);

        // Starting a new song resets dynamic pitch/tempo/volume while preserving host level.
        pinched.set_volume(0x80);
        pinched.set_level(0xC0);
        pinched.start(SongId(0));
        assert_eq!((pinched.tempo, pinched.pitch, pinched.volume, pinched.level), (0x100, 0, 0x100, 0xC0));
        normal.set_level(0xC0);
        normal.start(SongId(0));
        // Settle the DC blocker history from the previous render, then verify waveforms match closely.
        let (mut c, mut d) = (Vec::new(), Vec::new());
        normal.render_samples(4096, &mut c);
        pinched.render_samples(4096, &mut d);
        let max_tail_diff = c[2048..]
            .iter()
            .zip(&d[2048..])
            .fold(0.0f32, |m, (x, y)| m.max((x[0] - y[0]).abs()).max((x[1] - y[1]).abs()));
        assert!(max_tail_diff < 1e-4, "new song start must reset pinch pitch/tempo/volume, diff={max_tail_diff}");
    }

    #[test]
    fn rejects_invalid_and_wrong_wsc_roms() {
        assert_eq!(crate::rom::is_n1_battle_rom(&[]), Err(crate::rom::ExtractError::NotN1BattleRom));
        let mut fake = vec![0u8; crate::rom::N1_ROM_SIZE];
        let f = fake.len() - 16;
        fake[f] = 0xEA;
        fake[f + 6] = 0x36;
        fake[f + 7] = 0x01;
        fake[f + 8] = 0x01;
        fake[f + 10] = 0x06;
        // Wrong checksum (0 vs actual sum)
        assert!(matches!(
            crate::rom::is_n1_battle_rom(&fake),
            Err(crate::rom::ExtractError::BadChecksum { .. })
        ));
        // Fix checksum -> fails driver signature check
        let sum = fake[..fake.len() - 2]
            .iter()
            .fold(0u16, |acc, &b| acc.wrapping_add(u16::from(b)));
        fake[f + 14..f + 16].copy_from_slice(&sum.to_le_bytes());
        assert_eq!(crate::rom::is_n1_battle_rom(&fake), Ok(()));
        assert_eq!(
            crate::rom::extract(&fake).unwrap_err(),
            crate::rom::ExtractError::DriverSignatureMismatch
        );
    }

    #[test]
    fn real_rom_extracts_and_renders_all_16_bgm_tracks() {
        let Some(path) = std::env::var_os("SAITO_EXEN1B_ROM") else { return };
        let bytes = std::fs::read(&path).expect("read SAITO_EXEN1B_ROM");
        let bank = Arc::new(crate::rom::extract(&bytes).expect("extract N1 Battle ROM"));
        bank.validate().unwrap();

        for id in 0x02u16..=0x11 {
            let song = bank.song(SongId(id)).unwrap_or_else(|| panic!("missing song 0x{id:02x}"));
            assert_eq!(song.is_looping(), id != 0x02, "song 0x{id:02x} loop flag mismatch");
            let mut drv = Driver::new(bank.clone());
            drv.start(SongId(id));
            let mut out = Vec::new();
            drv.render_samples(OUT_RATE as usize * 5, &mut out);
            let mut peak = 0.0f32;
            let mut sum_sq = 0.0f64;
            for &[l, r] in &out {
                assert!(l.is_finite() && r.is_finite());
                peak = peak.max(l.abs()).max(r.abs());
                sum_sq += f64::from(l) * f64::from(l) + f64::from(r) * f64::from(r);
            }
            let rms = (sum_sq / (out.len() as f64 * 2.0)).sqrt();
            assert!(peak > 0.05 && peak <= 1.0, "song 0x{id:02x} unexpected peak={peak:.3}");
            assert!(rms > 0.01, "song 0x{id:02x} unexpectedly quiet rms={rms:.4}");
        }
    }
}
