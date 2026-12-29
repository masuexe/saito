//! Portable two-operator FM preview. This is a common voicing for both
//! games, not a hardware-specific preset. No platform MIDI device is used.
use super::{Event, SoundBank};
use crate::{FPS, MUSIC_PLAYER, Request, SAMPLE_RATE};
use std::{f32::consts::TAU, sync::Arc};

#[derive(Clone, Copy)]
struct Channel {
    bank: u8,
    program: u8,
    drums: bool,
    gain: f32,
    pan: f32,
    range: f32,
    coarse: f32,
    fine: f32,
    pitch: f32,
    vibrato: f32,
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            bank: 0,
            program: 0,
            drums: false,
            gain: 1.,
            pan: 0.5,
            range: 2.,
            coarse: 0.,
            fine: 0.,
            pitch: 1.,
            vibrato: 0.,
        }
    }
}

#[derive(Clone)]
struct Controls {
    channels: [Channel; 16],
    master: f32,
}

impl Default for Controls {
    fn default() -> Self {
        let mut channels = [Channel::default(); 16];
        channels[9].drums = true;
        Self {
            channels,
            master: 1.,
        }
    }
}

impl Controls {
    fn apply(&mut self, channel: u8, cmd: u8, arg: u8) {
        let value = arg & 63;
        let c = &mut self.channels[channel as usize];
        match cmd {
            0xb0 => self.master = (arg & 127) as f32 / 127.,
            0xba => self.channels[((arg >> 3) & 15) as usize].drums = arg & 7 == 1,
            0xe0 => c.program = c.bank | value,
            0xe1 => {
                c.bank = (value & 1) << 6;
                if value == 52 {
                    c.drums = true;
                }
            }
            0xe2 => c.gain = value as f32 / 63.,
            0xe3 => c.pan = value as f32 / 63.,
            0xe7 => c.range = value.max(1) as f32,
            0xe9 => c.fine = (value as f32 - 32.) / 32.,
            0xe4 | 0xe8 => {
                if cmd == 0xe4 {
                    c.coarse = value as f32 - 32.;
                } else {
                    c.fine = (value as f32 - 32.) / 32.;
                }
                c.pitch = 2f32.powf((c.coarse + c.fine) * c.range / (32. * 12.));
            }
            0xea => c.vibrato = value as f32 / 63. * 0.018,
            _ => {}
        }
    }
}

#[derive(Clone)]
struct Voice {
    channel: usize,
    step: f32,
    phase: f32,
    gain: f32,
    decay: f32,
    ratio: f32,
    index: f32,
    noise: f32,
    age: u32,
    end: u32,
}

impl Voice {
    fn new(channel: usize, c: Channel, key: u8, velocity: u8, end: u32) -> Self {
        // Frequency, modulator ratio, modulation depth, decay seconds, noise mix.
        let (hz, ratio, index, decay, noise) = if c.drums {
            match key {
                35 | 36 => (67., 1., 1., 0.075, 0.05),
                38..=40 => (190., 3., 1., 0.08, 0.75),
                42 | 44 | 46 | 49 | 51..=59 => (
                    4800.,
                    1.,
                    0.,
                    if matches!(key, 42 | 44) { 0.035 } else { 0.19 },
                    0.93,
                ),
                _ => (120. + (key % 12) as f32 * 16., 2., 1., 0.09, 0.2),
            }
        } else {
            let hz = 440. * 2f32.powf((key as f32 + 10. - 69.) / 12.);
            let (ratio, index, decay) = match c.program / 8 {
                0 | 3 => (2., 1.7, 0.48),
                1 | 14 => (4., 2.7, 0.23),
                4 => (1., 1.9, 0.65),
                5 | 6 | 11 => (1., 0.85, 3.),
                7 | 8 => (1., 2.4, 2.),
                9 => (2., 0.24, 2.),
                _ => (2., 1.4, 1.4),
            };
            (hz, ratio, index, decay, 0.)
        };
        Self {
            channel,
            step: TAU * hz / SAMPLE_RATE as f32,
            phase: 0.,
            gain: velocity as f32 / 63.,
            decay: (-1f32 / (SAMPLE_RATE as f32 * decay)).exp(),
            ratio,
            index,
            noise,
            age: 0,
            end,
        }
    }
}

#[derive(Clone)]
pub(crate) struct Driver {
    pub bank: Arc<SoundBank>,
    pub song: Option<u16>,
    pub level: u16,
    volume: u16,
    speed: f64,
    pitch: f32,
    time: f64,
    cursor: usize,
    controls: Controls,
    restart: Controls,
    voices: Vec<Voice>,
    noise: u32,
    fraction: f64,
}

impl Driver {
    pub fn new(bank: Arc<SoundBank>) -> Self {
        Self {
            bank,
            song: None,
            level: 256,
            volume: 256,
            speed: 1.,
            pitch: 1.,
            time: 0.,
            cursor: 0,
            controls: Controls::default(),
            restart: Controls::default(),
            voices: Vec::with_capacity(48),
            noise: 1,
            fraction: 0.,
        }
    }

    pub fn apply(&mut self, request: Request) {
        match request {
            Request::Start(id) => {
                self.song = self.bank.has_song(id.0).then_some(id.0);
                self.volume = 256;
                self.speed = 1.;
                self.pitch = 1.;
                self.time = 0.;
                self.cursor = 0;
                self.voices.clear();
                self.controls = Controls::default();
                self.restart = Controls::default();
                self.noise = 1;
            }
            Request::Stop(id) if self.song == Some(id.0) => self.song = None,
            Request::StopAll => self.song = None,
            Request::Volume { player, volume, .. } if player == MUSIC_PLAYER => {
                self.volume = volume.min(512)
            }
            Request::Pitch { player, pitch, .. } if player == MUSIC_PLAYER => {
                self.pitch = 2f32.powf(pitch.clamp(-3072, 3072) as f32 / 3072.)
            }
            Request::Tempo { player, tempo } if player == MUSIC_PLAYER => {
                self.speed = tempo.clamp(64, 1024) as f64 / 256.
            }
            _ => {}
        }
    }

    pub fn render(&mut self, count: Option<usize>, out: &mut Vec<[f32; 2]>) {
        let count = count.unwrap_or_else(|| {
            let n = self.fraction + SAMPLE_RATE as f64 / FPS;
            self.fraction = n.fract();
            n as usize
        });
        let Some(song) = self
            .song
            .and_then(|id| self.bank.songs[id as usize].as_ref())
        else {
            out.resize(out.len() + count, [0.; 2]);
            return;
        };
        let gain = 0.16 * self.level as f32 * self.volume as f32 / 65536.;
        for i in 0..count {
            if self.time >= song.end as f64 {
                let Some(start) = song.loop_start else {
                    self.song = None;
                    self.voices.clear();
                    out.resize(out.len() + count - i, [0.; 2]);
                    return;
                };
                self.time -= (song.end - start) as f64;
                self.controls = self.restart.clone();
                self.cursor = song.restart;
                for v in &mut self.voices {
                    v.end = start;
                }
            }
            let now = self.time as u32;
            while let Some(&(at, event)) = song.events.get(self.cursor) {
                if at > now {
                    break;
                }
                if self.cursor == song.restart {
                    self.restart = self.controls.clone();
                }
                self.cursor += 1;
                match event {
                    Event::Control(ch, cmd, arg) => self.controls.apply(ch, cmd, arg),
                    Event::Note {
                        channel,
                        key,
                        velocity,
                        end,
                    } => {
                        let ch = channel as usize;
                        if self.voices.len() == 48 {
                            self.voices.remove(0);
                        }
                        self.voices.push(Voice::new(
                            ch,
                            self.controls.channels[ch],
                            key,
                            velocity,
                            end,
                        ));
                    }
                }
            }
            let mut frame = [0.; 2];
            let lfo = (now as f32 * (TAU * 5.8 / SAMPLE_RATE as f32)).sin();
            self.voices.retain_mut(|v| {
                let c = self.controls.channels[v.channel];
                v.phase = (v.phase + v.step * c.pitch * self.pitch * (1. + lfo * c.vibrato)) % TAU;
                let mut sample = (v.phase + v.index * v.gain * (v.phase * v.ratio).sin()).sin();
                if v.noise > 0. {
                    self.noise = self.noise.wrapping_mul(1664525).wrapping_add(1013904223);
                    sample += (self.noise as i32 as f32 / i32::MAX as f32 - sample) * v.noise;
                }
                let s = sample * v.gain * c.gain * (v.age.min(64) as f32 / 64.);
                frame[0] += s * (1. - c.pan);
                frame[1] += s * c.pan;
                v.age += 1;
                v.gain *= if now >= v.end { 0.993 } else { v.decay };
                v.gain > 0.0001
            });
            out.push(frame.map(|s| (s * gain * self.controls.master).clamp(-1., 1.)));
            self.time += self.speed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_clears_song_controls_but_keeps_host_level() {
        let song = super::super::Song {
            events: vec![],
            loop_start: Some(0),
            end: SAMPLE_RATE,
            restart: 0,
        };
        let mut d = Driver::new(Arc::new(SoundBank {
            songs: vec![Some(song)],
        }));
        let start = Request::Start(m4a::SongId(0));
        d.level = 128;
        d.apply(start);
        d.apply(Request::Tempo {
            player: MUSIC_PLAYER,
            tempo: 282,
        });
        d.apply(Request::Pitch {
            player: MUSIC_PLAYER,
            tracks: u16::MAX,
            pitch: 256,
        });
        d.apply(Request::Volume {
            player: MUSIC_PLAYER,
            tracks: u16::MAX,
            volume: 64,
        });
        d.apply(Request::StopAll);
        d.apply(start);
        assert_eq!((d.level, d.volume, d.pitch, d.speed), (128, 256, 1., 1.));
        d.apply(Request::Start(m4a::SongId(1)));
        assert_eq!(d.song, None);
    }

    #[test]
    fn melodic_pitch_and_percussion_are_independent() {
        let mut controls = Controls::default();
        let tone = Voice::new(0, controls.channels[0], 59, 63, 100);
        assert!((tone.step * SAMPLE_RATE as f32 / TAU - 440.).abs() < 0.001);
        controls.apply(0, 0xe7, 12);
        controls.apply(0, 0xe4, 48);
        assert!((controls.channels[0].pitch - 2f32.sqrt()).abs() < 0.0001);
        controls.apply(1, 0xe1, 52);
        let drum = Voice::new(1, controls.channels[1], 38, 63, 100);
        assert!(drum.noise > 0.);
        assert_eq!(controls.channels[1].pitch, 1.);
        assert!(!controls.channels[0].drums);
    }
}
