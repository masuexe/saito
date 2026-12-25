//! Real-time WonderSwan Color audio driver for *Rockman EXE N1 Battle* and *Rockman EXE WS*.
//!
//! Steps each game's original sequencer at WonderSwan's native Line-0 / VBlank frame rate
//! (`3_072_000 / 40_704 ≈ 75.4717 Hz`) and renders cycle-averaged (box-filtered) stereo `f32`
//! audio via [`crate::psg::WsPsg`] at [`crate::OUT_RATE`] (`32768 Hz`).

use crate::bank::{N1BattleBank, SongId, SoundBank, read_i16};
use crate::psg::{DRIVER_TICKS_PER_SAMPLE, WsPsg};
use crate::ws_driver::WsSequencer;
use std::sync::Arc;

/// GBA host frame cycles (matching `m4a` and `sdat`: `280_896 / 512 = 548.625` samples/frame).
const FRAME_CYCLES: u32 = 280_896;
const CYCLES_PER_SAMPLE: u32 = 512;

/// Master loudness calibration scalar so WSC BGM sits evenly alongside GBA `m4a` and NDS `sdat`
/// (`~0.11..0.19` RMS, peaks safely under `0.85`).
const N1_MASTER_GAIN: f32 = 0.78;
/// Loudness calibration for *Rockman EXE WS* (Bandai driver uses peak base_vol `8..11` across 4 ch).
const WS_MASTER_GAIN: f32 = 0.85;

// Channel status flags matching `0x07(%si)` in `0x3E95:0000` (N1 Battle).
const FLAG_STOPPED: u16 = 0x0001;
const FLAG_MASKED: u16 = 0x0002;
const FLAG_TIE: u16 = 0x0004;
const FLAG_DIRTY_PITCH: u16 = 0x0008;
const FLAG_DIRTY_WAVE: u16 = 0x0010;
const FLAG_DIRTY_VOL: u16 = 0x0020;
const FLAG_DIRTY_NOISE: u16 = 0x0080;
const FLAG_MUTED: u16 = 0x0100;

/// One of the 8 N1 Battle sequencer voice channels (`0..4` = priority/SFX/drum, `4..8` = BGM).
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

/// N1 Battle drum control track (`cmd 9`, RAM `0x130..0x13C`).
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

/// Sequencer state for *Rockman EXE N1 Battle* (`0x3E95:0000`).
#[derive(Clone, Debug)]
struct N1Sequencer {
    voices: [Voice; 8],
    drum_track: DrumTrack,
}

impl Default for N1Sequencer {
    fn default() -> Self {
        Self {
            voices: std::array::from_fn(|_| Voice::default()),
            drum_track: DrumTrack::default(),
        }
    }
}

impl N1Sequencer {
    fn is_playing(&self) -> bool {
        !self.drum_track.stopped || self.voices.iter().any(|v| v.flags & FLAG_STOPPED == 0)
    }

    fn stop_all(&mut self, bank: &N1BattleBank, psg: &mut WsPsg) {
        for v in &mut self.voices {
            *v = Voice::default();
        }
        self.drum_track = DrumTrack::default();
        let default_wave = bank.waveforms.first().copied().unwrap_or([0; 16]);
        psg.reset(default_wave, 0x0F);
    }

    fn start(&mut self, id: SongId, bank: &N1BattleBank, psg: &mut WsPsg) -> bool {
        self.stop_all(bank, psg);
        let Some(song) = bank.song(id) else {
            return false;
        };
        self.load_tracks(&song.tracks, false);
        // Step tick 0 immediately so initial registers/waveforms are latched cleanly.
        self.step_tick(bank, psg);
        true
    }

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
    fn step_tick(&mut self, bank: &N1BattleBank, psg: &mut WsPsg) {
        self.step_drum_track(bank);

        for idx in 0..4 {
            if self.voices[idx].flags & FLAG_STOPPED != 0 {
                continue;
            }
            if self.voices[idx].duration == 0 {
                self.fetch_voice_events(idx, bank);
            }
            if self.voices[idx].flags & FLAG_STOPPED == 0 {
                self.update_voice_envelopes(idx, bank);
            }
            self.write_hw(idx, idx, bank, psg);
        }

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
                self.fetch_voice_events(idx, bank);
            }
            if self.voices[idx].flags & FLAG_STOPPED == 0 {
                self.update_voice_envelopes(idx, bank);
                if self.voices[idx].flags & FLAG_MASKED != 0 {
                    continue;
                }
            }
            self.write_hw(idx, hw_ch, bank, psg);
        }
    }

    fn step_drum_track(&mut self, bank: &N1BattleBank) {
        if self.drum_track.stopped {
            return;
        }
        if self.drum_track.duration != 0 {
            self.drum_track.duration -= 1;
            return;
        }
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

    fn fetch_voice_events(&mut self, idx: usize, bank: &N1BattleBank) {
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

    fn update_voice_envelopes(&mut self, idx: usize, bank: &N1BattleBank) {
        let v = &mut self.voices[idx];

        if v.duration == v.gate && (v.flags & FLAG_TIE == 0) {
            v.cur_vol = 0;
            v.flags |= FLAG_DIRTY_VOL | FLAG_MUTED;
        } else if v.flags & FLAG_MUTED == 0 {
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

    fn write_hw(&mut self, voice_idx: usize, hw_ch: usize, bank: &N1BattleBank, psg: &mut WsPsg) {
        let flags = self.voices[voice_idx].flags;

        if flags & FLAG_DIRTY_NOISE != 0 {
            self.voices[voice_idx].flags &= !FLAG_DIRTY_NOISE;
            if hw_ch == 3 {
                let mode = self.voices[voice_idx].noise_mode;
                if mode == 0 {
                    psg.ch4_noise_enable = false;
                } else {
                    psg.ch4_noise_enable = true;
                    psg.noise_tap = mode.wrapping_sub(1) & 0x07;
                    psg.lfsr = 0;
                }
            }
        }

        if flags & FLAG_DIRTY_WAVE != 0 {
            self.voices[voice_idx].flags &= !FLAG_DIRTY_WAVE;
            let wave_id = self.voices[voice_idx].wave_id;
            if let Some(&wave) = bank.waveforms.get(wave_id) {
                psg.hw[hw_ch].wave = wave;
            }
        }

        if flags & FLAG_DIRTY_PITCH != 0 {
            self.voices[voice_idx].flags &= !FLAG_DIRTY_PITCH;
            let v = &self.voices[voice_idx];
            let pitch = v.base_pitch.wrapping_add_signed(v.pitch_mod) & 0x07FF;
            psg.hw[hw_ch].period = pitch;
        }

        if flags & FLAG_DIRTY_VOL != 0 {
            self.voices[voice_idx].flags &= !FLAG_DIRTY_VOL;
            let cur_vol = self.voices[voice_idx].cur_vol;
            let pan = self.voices[voice_idx].pan_atten;
            let r_att = pan & 0x0F;
            let l_att = pan >> 4;
            let vol_r = cur_vol.saturating_sub(r_att).min(15);
            let vol_l = (cur_vol & 0x0F).saturating_sub(l_att).min(15);
            psg.hw[hw_ch].vol_l = vol_l;
            psg.hw[hw_ch].vol_r = vol_r;
        }
    }
}

#[derive(Clone, Debug)]
enum Sequencer {
    N1Battle(N1Sequencer),
    ExeWs(WsSequencer),
}

/// Pure-Rust WonderSwan Color audio driver supporting both *Rockman EXE N1 Battle* and *Rockman EXE WS*.
#[derive(Clone)]
pub struct Driver {
    bank: Arc<SoundBank>,
    seq: Sequencer,
    psg: WsPsg,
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
    /// Buffered stereo samples produced by [`Self::step_frame`].
    out_buf: Vec<[f32; 2]>,
}

impl Driver {
    pub fn new(bank: Arc<SoundBank>) -> Self {
        let seq = match &*bank {
            SoundBank::N1Battle(_) => Sequencer::N1Battle(N1Sequencer::default()),
            SoundBank::ExeWs(_) => Sequencer::ExeWs(WsSequencer::default()),
        };
        let mut drv = Self {
            bank,
            seq,
            psg: WsPsg::default(),
            song: None,
            tempo: 0x100,
            pitch: 0,
            volume: 0x100,
            level: 0x100,
            tick_acc: 0.0,
            frame_rem: 0,
            out_buf: Vec::new(),
        };
        drv.stop_all();
        drv
    }

    pub fn bank(&self) -> &Arc<SoundBank> {
        &self.bank
    }

    /// Currently active song ID, or `None` if stopped/finished.
    pub fn song(&self) -> Option<SongId> {
        self.is_playing().then_some(self.song).flatten()
    }

    /// Whether any sequencer channel is still active.
    pub fn is_playing(&self) -> bool {
        match &self.seq {
            Sequencer::N1Battle(s) => s.is_playing(),
            Sequencer::ExeWs(s) => s.is_playing(),
        }
    }

    /// Start playing song `id` from its beginning.
    /// Resets per-song dynamic controls (`tempo`, `pitch`, `volume`) while preserving host `level`.
    pub fn start(&mut self, id: SongId) {
        self.stop_all();
        self.tempo = 0x100;
        self.pitch = 0;
        self.volume = 0x100;
        let started = match (&mut self.seq, &*self.bank) {
            (Sequencer::N1Battle(s), SoundBank::N1Battle(b)) => s.start(id, b, &mut self.psg),
            (Sequencer::ExeWs(s), SoundBank::ExeWs(b)) => {
                if let Some(song) = b.song(id) {
                    s.start(song, b, &mut self.psg);
                    true
                } else {
                    false
                }
            }
            _ => false,
        };
        if started {
            self.song = Some(id);
        }
    }

    /// Stop only if `id` is the song currently playing.
    pub fn stop_song(&mut self, id: SongId) {
        if self.song == Some(id) {
            self.stop_all();
        }
    }

    /// Stop all channels and silence the hardware PSG.
    pub fn stop_all(&mut self) {
        match (&mut self.seq, &*self.bank) {
            (Sequencer::N1Battle(s), SoundBank::N1Battle(b)) => s.stop_all(b, &mut self.psg),
            (Sequencer::ExeWs(s), SoundBank::ExeWs(b)) => s.stop_all(b, &mut self.psg),
            _ => {}
        }
        self.song = None;
        self.tick_acc = 0.0;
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
        let master_gain = match &*self.bank {
            SoundBank::N1Battle(_) => N1_MASTER_GAIN,
            SoundBank::ExeWs(_) => WS_MASTER_GAIN,
        };
        let gain = master_gain * (f32::from(self.volume) / 256.0) * (f32::from(self.level) / 256.0);

        for _ in 0..count {
            self.tick_acc += tick_step;
            while self.tick_acc >= 1.0 {
                self.tick_acc -= 1.0;
                if self.is_playing() {
                    match (&mut self.seq, &*self.bank) {
                        (Sequencer::N1Battle(s), SoundBank::N1Battle(b)) => s.step_tick(b, &mut self.psg),
                        (Sequencer::ExeWs(s), SoundBank::ExeWs(b)) => s.step_tick(b, &mut self.psg),
                        _ => {}
                    }
                } else {
                    self.song = None;
                }
            }

            out.push(self.psg.render_sample(pitch_scale, gain));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OUT_RATE;
    use crate::bank::{ExeWsBank, PitchEnvelope, Song, VolumeEnvelope, WsSong, WsTrack};

    fn minimal_n1_bank(track_data: Vec<u8>) -> Arc<SoundBank> {
        let mut pitch_table = [0u16; 96];
        // A4-ish period (2048 - 215 = 1833 -> ~446 Hz)
        pitch_table[45] = 0x0729;
        let looping = crate::bank::track_is_looping(&track_data, 5, 0);
        Arc::new(SoundBank::N1Battle(N1BattleBank {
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
        }))
    }

    fn minimal_ws_bank(track_words: &[u8]) -> Arc<SoundBank> {
        let mut pitch_table = [0u16; 143];
        pitch_table[0x39] = 0x076F; // A4
        let mut vol_scale_table = [0u8; 256];
        for e in 0..16u8 {
            for v in 0..16u8 {
                let s = ((u16::from(e) * u16::from(v) + 7) / 15).min(15) as u8;
                vol_scale_table[usize::from((e << 4) | v)] = s << 4;
            }
        }
        let mut blob = vec![0u8; 4]; // track header: speed=8, wave=0, vol=12, mode=0
        blob[0] = 0x08;
        blob[1] = 0x00;
        blob[2] = 0x0C;
        blob[3] = 0x00;
        blob.extend_from_slice(track_words);
        let mut budget = 10_000;
        let looping = crate::bank::ws_track_is_looping_budgeted(&blob, 0, &mut budget).unwrap();
        Arc::new(SoundBank::ExeWs(ExeWsBank {
            pitch_table,
            waveforms: vec![[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0]],
            volume_envelopes: [0xF0; 160],
            vol_scale_table,
            vibrato_table: [0; 256],
            sweep_table: [0; 15],
            song_blob: blob,
            songs: vec![None, Some(WsSong { tracks: vec![WsTrack { slot: 4, hw_ch: 0, offset: 0 }], looping })],
        }))
    }

    #[test]
    fn renders_audible_square_and_stops_on_end() {
        let bank = minimal_n1_bank(vec![0xF6, 0, 0xF7, 0, 0xF5, 0, 0xFD, 12, 45, 20, 0xFF]);
        assert!(!bank.is_looping(SongId(0)).unwrap());
        let mut drv = Driver::new(bank);
        drv.start(SongId(0));
        assert!(drv.is_playing());

        let mut samples = Vec::new();
        drv.render_samples(4096, &mut samples);
        let peak = samples.iter().fold(0.0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()));
        assert!(peak > 0.05, "expected audible output, peak={peak}");

        samples.clear();
        drv.render_samples(16_384, &mut samples);
        assert!(!drv.is_playing(), "non-looping track should have stopped");
        assert_eq!(drv.song(), None);
    }

    #[test]
    fn ws_driver_renders_audible_square_loops_and_stops_on_end() {
        // Non-looping: play note 0x39 for 10 steps (20 VBlanks), then 0xFF end.
        let bank = minimal_ws_bank(&[0x39, 10, 0xFF, 0xFF]);
        assert!(!bank.is_looping(SongId(1)).unwrap());
        let mut drv = Driver::new(bank);
        drv.start(SongId(1));
        assert!(drv.is_playing());

        let mut samples = Vec::new();
        drv.render_samples(4096, &mut samples);
        let peak = samples.iter().fold(0.0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()));
        assert!(peak > 0.05, "expected audible EXEWS output, peak={peak}");

        samples.clear();
        drv.render_samples(16_384, &mut samples);
        assert!(!drv.is_playing(), "non-looping EXEWS track should have stopped");
        assert_eq!(drv.song(), None);

        // Looping: mark slot 0, play note 0x39 for 8 steps, infinite jump to slot 0.
        let loop_bank = minimal_ws_bank(&[0xFD, 0xF0, 0x39, 8, 0xB0, 0xF0]);
        assert!(loop_bank.is_looping(SongId(1)).unwrap());
        let mut ldrv = Driver::new(loop_bank);
        ldrv.start(SongId(1));
        let mut warmup = Vec::new();
        ldrv.render_samples(2048, &mut warmup);
        let mut snap = ldrv.clone();
        let (mut a, mut b) = (Vec::new(), Vec::new());
        ldrv.render_samples(4096, &mut a);
        snap.render_samples(4096, &mut b);
        assert_eq!(a, b, "cloned EXEWS driver must render identically");
    }

    #[test]
    fn clone_snapshot_is_sample_identical() {
        let bank = minimal_n1_bank(vec![0xF6, 0, 0xF7, 0, 0xF5, 0, 0xFD, 10, 45, 12, 0xF0, 0xFB, 0xFF]);
        assert!(bank.is_looping(SongId(0)).unwrap());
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
        let bank = minimal_n1_bank(vec![0xF6, 0, 0xF7, 0, 0xF5, 0, 0xFD, 10, 45, 12, 0xF0, 0xFB, 0xFF]);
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

        pinched.set_volume(0x80);
        pinched.set_level(0xC0);
        pinched.start(SongId(0));
        assert_eq!((pinched.tempo, pinched.pitch, pinched.volume, pinched.level), (0x100, 0, 0x100, 0xC0));
        normal.set_level(0xC0);
        normal.start(SongId(0));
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
        assert!(matches!(
            crate::rom::is_n1_battle_rom(&fake),
            Err(crate::rom::ExtractError::BadChecksum { .. })
        ));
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
            let info = bank.song_info(SongId(id)).unwrap_or_else(|| panic!("missing song 0x{id:02x}"));
            assert_eq!(info.is_looping(), id != 0x02, "song 0x{id:02x} loop flag mismatch");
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

    #[test]
    fn real_exews_rom_extracts_and_renders_all_16_bgm_tracks() {
        let Some(path) = std::env::var_os("SAITO_EXEWS_ROM") else { return };
        let bytes = std::fs::read(&path).expect("read SAITO_EXEWS_ROM");
        let bank = Arc::new(crate::rom::extract_exe_ws(&bytes).expect("extract EXE WS ROM"));
        bank.validate().unwrap();

        for id in 0x01u16..=0x10 {
            let info = bank.song_info(SongId(id)).unwrap_or_else(|| panic!("missing WS song 0x{id:02x}"));
            assert_eq!(info.is_looping(), id != 0x01, "WS song 0x{id:02x} loop flag mismatch");
            let mut drv = Driver::new(bank.clone());
            drv.start(SongId(id));
            let mut out = Vec::new();
            drv.render_samples(OUT_RATE as usize * 10, &mut out);
            let mut peak = 0.0f32;
            let mut sum_sq = 0.0f64;
            for &[l, r] in &out {
                assert!(l.is_finite() && r.is_finite());
                peak = peak.max(l.abs()).max(r.abs());
                sum_sq += f64::from(l) * f64::from(l) + f64::from(r) * f64::from(r);
            }
            let rms = (sum_sq / (out.len() as f64 * 2.0)).sqrt();
            eprintln!("EXEWS song 0x{id:02x}: tracks={} looping={} peak={peak:.3} rms={rms:.4}", info.track_count, info.looping);
            assert!(peak > 0.05 && peak <= 1.0, "WS song 0x{id:02x} unexpected peak={peak:.3}");
            assert!(rms > 0.01, "WS song 0x{id:02x} unexpectedly quiet rms={rms:.4}");
        }

        // Verify non-looping title theme (`0x01`) plays ~40s and terminates cleanly on its own.
        let mut title = Driver::new(bank);
        title.start(SongId(0x01));
        let mut tail = Vec::new();
        for _ in 0..50 {
            tail.clear();
            title.render_samples(OUT_RATE as usize, &mut tail);
            if !title.is_playing() {
                break;
            }
        }
        assert!(!title.is_playing(), "EXEWS title theme (0x01) should finish cleanly");
        assert_eq!(title.song(), None);
    }
}
