//! A music sequence and independent SSAR players sharing one NitroComposer bank.
use super::{MUSIC_PLAYER, Request};
use sdat::{Driver, SongId, SoundBank};
use std::sync::Arc;

// Bound the simultaneous effect players even for a looping effect or an
// unbounded stream of different cues. Reuse idle players on the audio thread.
const EFFECT_PLAYERS: usize = 16;

#[derive(Clone)]
pub(super) struct Nitro {
    pub music: Driver,
    effects: Vec<Driver>,
    effects_level: u16,
    mix: Vec<[f32; 2]>,
}

impl Nitro {
    pub fn new(bank: Arc<SoundBank>) -> Self {
        Self { music: Driver::new(bank), effects: Vec::new(), effects_level: 256, mix: Vec::new() }
    }

    pub fn set_levels(&mut self, music: u16, effects: u16) {
        self.music.set_level(music);
        self.effects_level = effects;
        for player in &mut self.effects {
            player.set_level(effects);
        }
    }

    fn start(&mut self, id: SongId) {
        let bank = self.music.bank();
        if bank.streams.contains_key(&id.0) {
            self.music.start(id);
            return;
        }
        let Some(song) = bank.song(id) else { return };
        if song.archive_entry.is_none() {
            self.music.start(id);
            return;
        }
        // Re-trigger an active effect on its own player. At capacity,
        // replace a lower or equal priority effect only.
        let slot = self.effects.iter().position(|d| d.song() == Some(id))
            .or_else(|| self.effects.iter().position(|d| !d.is_playing()));
        let slot = match slot {
            Some(i) => i,
            None if self.effects.len() < EFFECT_PLAYERS => {
                self.effects.push(Driver::new(bank.clone()));
                self.effects.len() - 1
            }
            None => {
                let quietest = self.effects.iter().enumerate().filter_map(|(i, d)| {
                    Some((bank.song(d.song()?)?.player_priority, i))
                }).min();
                let Some((priority, i)) = quietest else { return };
                if priority > song.player_priority {
                    return;
                }
                i
            }
        };
        self.effects[slot].set_level(self.effects_level);
        self.effects[slot].start(id);
    }

    pub fn apply(&mut self, request: Request) {
        match request {
            Request::Start(id) => self.start(SongId(id.0)),
            Request::Stop(id) => {
                self.music.stop_song(SongId(id.0));
                for player in &mut self.effects {
                    player.stop_song(SongId(id.0));
                }
            }
            Request::StopAll => {
                self.music.stop_all();
                for player in &mut self.effects {
                    player.stop_all();
                }
            }
            Request::Tempo { player, tempo } if player == MUSIC_PLAYER => self.music.set_tempo(tempo),
            Request::Pitch { player, pitch, .. } if player == MUSIC_PLAYER => self.music.set_pitch(pitch),
            Request::Volume { player, volume, .. } if player == MUSIC_PLAYER => self.music.set_volume(volume),
            Request::Tempo { .. } | Request::Pitch { .. } | Request::Volume { .. } => {}
        }
    }

    pub fn render(&mut self, samples: Option<usize>, out: &mut Vec<[f32; 2]>) {
        let start = out.len();
        if let Some(count) = samples {
            self.music.render_samples(count, out);
        } else {
            self.music.step_frame();
            self.music.take_output(out);
        }
        let frame = &mut out[start..];
        for player in &mut self.effects {
            if !player.is_playing() {
                continue;
            }
            self.mix.clear();
            player.render_samples(frame.len(), &mut self.mix);
            for (sample, fx) in frame.iter_mut().zip(&self.mix) {
                sample[0] = (sample[0] + fx[0]).clamp(-1.0, 1.0);
                sample[1] = (sample[1] + fx[1]).clamp(-1.0, 1.0);
            }
        }
    }
}
