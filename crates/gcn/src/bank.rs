//! Lazy on-demand GameCube sound bank backed by an open `.rvz`, `.iso`/`.gcm`,
//! Stored `.zip`, or compact `.gcnbgm` audio pack.

use std::collections::BTreeMap;
use std::io::SeekFrom;
use std::sync::{Arc, Mutex, OnceLock};

use crate::disc::{Disc, DiscDspEntry, DiscThpEntry, OpenError, ReadSeek};
use crate::dsp::{DspHeader, FRAME_BYTES, HEADER_SIZE, SAMPLES_PER_FRAME};
use crate::pack::{PACK_MAGIC, PackReader};
use crate::thp::{ThpPacketHeader, read_thp_audio};

/// Index into a [`SoundBank`]'s song table (`0..=29` DSP BGM, `30..=32` THP OP/ED).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SongId(pub u16);

/// Native container format of one track in the bank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackKind {
    /// Stereo paired `.dsp` ADPCM streams (`audio/*_L.dsp` + `audio/*_R.dsp`, 32 kHz).
    Dsp,
    /// Stereo audio extracted from a `.thp` movie (`THPFiles/*.thp`, 48 kHz).
    Thp,
}

/// Cache state of a lazy track slot inside [`SoundBank`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackLoadState {
    /// Not yet read from disc/pack.
    Unloaded,
    /// Loaded and ready for zero-I/O playback.
    Loaded,
    /// Track failed to read or decode (or song ID not present).
    Failed,
}

/// Lightweight track metadata available immediately upon opening the disc.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackInfo {
    pub kind: TrackKind,
    pub looping: bool,
    pub volume: u8,
}

/// Compressed stereo ADPCM payload for one track (loaded lazily on first play).
#[derive(Clone, Debug)]
pub enum TrackData {
    DspStereo {
        sample_rate: u32,
        num_samples: u32,
        loop_frame: Option<usize>,
        volume: u8,
        left_coefs: [i16; 16],
        right_coefs: [i16; 16],
        left_init: (i16, i16),
        right_init: (i16, i16),
        left_adpcm: Vec<u8>,
        right_adpcm: Vec<u8>,
    },
    ThpStereo {
        sample_rate: u32,
        num_samples: u32,
        volume: u8,
        packets: Vec<ThpPacketHeader>,
        adpcm: Vec<u8>,
    },
}

impl TrackData {
    /// Parse a stereo `.dsp` pair (`*_L.dsp` + `*_R.dsp`) with loop & volume from `main.dol`.
    pub fn from_dsp_pair(
        left: &[u8],
        right: &[u8],
        volume: u8,
        looping: bool,
        loop_byte_off: u32,
    ) -> Result<Self, OpenError> {
        let lh = DspHeader::parse(left)?;
        let rh = DspHeader::parse(right)?;
        let left_adpcm = left
            .get(HEADER_SIZE..)
            .filter(|b| b.len() >= FRAME_BYTES)
            .ok_or_else(|| OpenError::InvalidFormat("empty left DSP payload".into()))?
            .to_vec();
        let right_adpcm = right
            .get(HEADER_SIZE..)
            .filter(|b| b.len() >= FRAME_BYTES)
            .ok_or_else(|| OpenError::InvalidFormat("empty right DSP payload".into()))?
            .to_vec();
        let avail_frames = (left_adpcm.len() / FRAME_BYTES).min(right_adpcm.len() / FRAME_BYTES);
        let max_samples = (avail_frames * SAMPLES_PER_FRAME) as u32;
        let num_samples = lh.num_samples.min(rh.num_samples).min(max_samples);
        if num_samples == 0 {
            return Err(OpenError::InvalidFormat("DSP track has zero decodable samples".into()));
        }
        let loop_frame = if looping {
            let f = (loop_byte_off as usize) / FRAME_BYTES;
            Some(if f < avail_frames { f } else { 0 })
        } else {
            None
        };
        Ok(Self::DspStereo {
            sample_rate: lh.sample_rate,
            num_samples,
            loop_frame,
            volume,
            left_coefs: lh.coefs,
            right_coefs: rh.coefs,
            left_init: (lh.init_yn1, lh.init_yn2),
            right_init: (rh.init_yn1, rh.init_yn2),
            left_adpcm,
            right_adpcm,
        })
    }

    pub fn info(&self) -> TrackInfo {
        match self {
            Self::DspStereo { loop_frame, volume, .. } => TrackInfo {
                kind: TrackKind::Dsp,
                looping: loop_frame.is_some(),
                volume: *volume,
            },
            Self::ThpStereo { volume, .. } => TrackInfo {
                kind: TrackKind::Thp,
                looping: false,
                volume: *volume,
            },
        }
    }
}

pub(crate) trait TrackSource: Send {
    fn load_track(&mut self, song_id: u16) -> Result<TrackData, OpenError>;
}

struct DiscSource {
    disc: Disc,
    dsp: BTreeMap<u16, DiscDspEntry>,
    thp: BTreeMap<u16, DiscThpEntry>,
}

impl TrackSource for DiscSource {
    fn load_track(&mut self, song_id: u16) -> Result<TrackData, OpenError> {
        if let Some(&e) = self.dsp.get(&song_id) {
            let left = self.disc.read_vec(e.left_off, e.left_size as usize)?;
            let right = self.disc.read_vec(e.right_off, e.right_size as usize)?;
            return TrackData::from_dsp_pair(&left, &right, e.volume, e.looping, e.loop_byte_off);
        }
        if let Some(&e) = self.thp.get(&song_id) {
            let file_off = e.file_off;
            let file_size = u64::from(e.file_size);
            let mut reader = |off: u64, dst: &mut [u8]| self.disc.read_at(off, dst);
            let audio = read_thp_audio(&mut reader, file_off, file_size)?;
            return Ok(TrackData::ThpStereo {
                sample_rate: audio.sample_rate,
                num_samples: audio.num_samples,
                volume: e.volume,
                packets: audio.packets,
                adpcm: audio.adpcm,
            });
        }
        Err(OpenError::InvalidFormat(format!("track {song_id} not present on disc")))
    }
}

struct TrackSlot {
    info: TrackInfo,
    data: OnceLock<Option<Arc<TrackData>>>,
}

/// On-demand GameCube sound bank for *Rockman EXE Transmission*.
pub struct SoundBank {
    game_id: [u8; 6],
    slots: BTreeMap<u16, TrackSlot>,
    source: Option<Mutex<Box<dyn TrackSource>>>,
}

impl SoundBank {
    /// Open a GameCube image (`.rvz`, `.iso`, `.gcm`, Stored `.zip`) or a compact
    /// `.gcnbgm` audio pack without eagerly loading track payloads.
    pub fn open_reader(mut reader: Box<dyn ReadSeek>) -> Result<Self, OpenError> {
        reader.seek(SeekFrom::Start(0))?;
        let mut magic = [0u8; 8];
        reader.read_exact(&mut magic)?;
        reader.seek(SeekFrom::Start(0))?;

        if &magic == PACK_MAGIC {
            let pack = PackReader::open(reader)?;
            let game_id = pack.game_id;
            let mut slots = BTreeMap::new();
            for (song_id, info) in pack.track_infos() {
                slots.insert(song_id, TrackSlot { info, data: OnceLock::new() });
            }
            return Ok(Self {
                game_id,
                slots,
                source: Some(Mutex::new(Box::new(pack))),
            });
        }

        let disc = Disc::open(reader)?;
        let game_id = disc.game_id;
        let mut slots = BTreeMap::new();
        let mut dsp = BTreeMap::new();
        let mut thp = BTreeMap::new();

        for &e in &disc.dsp_entries {
            slots.insert(
                e.song_id,
                TrackSlot {
                    info: TrackInfo {
                        kind: TrackKind::Dsp,
                        looping: e.looping,
                        volume: e.volume,
                    },
                    data: OnceLock::new(),
                },
            );
            dsp.insert(e.song_id, e);
        }
        for &e in &disc.thp_entries {
            slots.insert(
                e.song_id,
                TrackSlot {
                    info: TrackInfo {
                        kind: TrackKind::Thp,
                        looping: false,
                        volume: e.volume,
                    },
                    data: OnceLock::new(),
                },
            );
            thp.insert(e.song_id, e);
        }

        let src = DiscSource { disc, dsp, thp };
        Ok(Self {
            game_id,
            slots,
            source: Some(Mutex::new(Box::new(src))),
        })
    }

    /// Construct an in-memory bank directly from pre-built tracks (for unit tests).
    pub fn from_tracks(game_id: [u8; 6], tracks: impl IntoIterator<Item = (SongId, TrackData)>) -> Self {
        let mut slots = BTreeMap::new();
        for (id, track) in tracks {
            let info = track.info();
            let lock = OnceLock::new();
            let _ = lock.set(Some(Arc::new(track)));
            slots.insert(id.0, TrackSlot { info, data: lock });
        }
        Self {
            game_id,
            slots,
            source: None,
        }
    }

    /// Six-byte GameCube disc ID (e.g. `b"GREJ08"`, `b"GREE08"`, `b"GREP08"`).
    pub fn game_id(&self) -> &[u8; 6] {
        &self.game_id
    }

    /// Whether `id` is available in this disc/pack.
    pub fn has_song(&self, id: SongId) -> bool {
        self.slots.contains_key(&id.0)
    }

    /// Whether `id` loops seamlessly (`None` if not present).
    pub fn is_looping(&self, id: SongId) -> Option<bool> {
        self.slots.get(&id.0).map(|s| s.info.looping)
    }

    /// Lightweight metadata for `id` (`None` if not present).
    pub fn track_info(&self, id: SongId) -> Option<TrackInfo> {
        self.slots.get(&id.0).map(|s| s.info)
    }

    /// Number of tracks present in this bank (typically 32 for US, 33 for JP).
    pub fn track_count(&self) -> usize {
        self.slots.len()
    }

    /// Non-blocking check returning whether track `id` is unloaded, loaded, or failed.
    pub fn load_state(&self, id: SongId) -> TrackLoadState {
        let Some(slot) = self.slots.get(&id.0) else {
            return TrackLoadState::Failed;
        };
        match slot.data.get() {
            None => TrackLoadState::Unloaded,
            Some(Some(_)) => TrackLoadState::Loaded,
            Some(None) => TrackLoadState::Failed,
        }
    }

    /// Non-blocking check returning `Some` if track `id` is already cached in memory.
    pub fn try_get_loaded(&self, id: SongId) -> Option<Arc<TrackData>> {
        self.slots.get(&id.0)?.data.get().and_then(Clone::clone)
    }

    /// Preload compressed ADPCM data for `id` into the cache (safe to call from a worker thread
    /// before scheduling audio playback so the audio thread performs zero disc I/O).
    pub fn preload(&self, id: SongId) -> bool {
        self.load_track(id).is_some()
    }

    /// Lazily load and cache the compressed ADPCM payload for `id`.
    pub(crate) fn load_track(&self, id: SongId) -> Option<Arc<TrackData>> {
        let slot = self.slots.get(&id.0)?;
        slot.data
            .get_or_init(|| {
                let src = self.source.as_ref()?;
                let mut guard = src.lock().unwrap_or_else(|e| e.into_inner());
                guard.load_track(id.0).ok().map(Arc::new)
            })
            .clone()
    }
}
