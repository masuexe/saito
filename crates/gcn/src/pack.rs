//! Compact audio-only `.gcnbgm` archive format for mobile/WASM sandboxes and
//! compressed `.zip` imports.
//!
//! Stores only the extracted DSP ADPCM L/R pairs and THP stereo audio packets
//! (omitting all 3D models, textures, and THP JPEG video frames) with a flat
//! directory so individual tracks still load lazily on demand.

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom, Write};

use crate::bank::{TrackData, TrackInfo, TrackKind, TrackSource};
use crate::disc::{Disc, OpenError, ReadSeek, is_transmission_game_id};
use crate::dsp::{DspHeader, FRAME_BYTES};
use crate::thp::{ThpPacketHeader, read_thp_audio};

/// File header magic for a Saito compact GameCube BGM pack.
pub const PACK_MAGIC: &[u8; 8] = b"SGCB\x01\0\0\0";
const HEADER_LEN: usize = 16;
const ENTRY_LEN: usize = 40;
const PACKET_HDR_LEN: usize = 80;
const KIND_DSP: u8 = 1;
const KIND_THP: u8 = 2;

#[derive(Clone, Copy)]
struct PackEntry {
    song_id: u16,
    kind: u8,
    volume: u8,
    looping: bool,
    sample_rate: u32,
    num_samples: u32,
    loop_frame: u32,
    data_offset: u64,
    data_size: u64,
}

/// Extract only the audio tracks from `disc` into `out` (streaming one track at
/// a time so peak memory stays under ~10 MiB).
pub fn write_pack<W: Write + Seek>(disc: &mut Disc, out: &mut W) -> Result<(), OpenError> {
    let dsp_entries = disc.dsp_entries.clone();
    let thp_entries = disc.thp_entries.clone();
    let total = dsp_entries.len() + thp_entries.len();
    let dir_size = (total * ENTRY_LEN) as u64;
    let payload_start = HEADER_LEN as u64 + dir_size;

    // Reserve space for header + directory.
    out.seek(SeekFrom::Start(0))?;
    out.write_all(&vec![0u8; payload_start as usize])?;

    let mut entries = Vec::with_capacity(total);
    let mut cursor = payload_start;

    for e in &dsp_entries {
        let left = disc.read_vec(e.left_off, e.left_size as usize)?;
        let right = disc.read_vec(e.right_off, e.right_size as usize)?;
        let lh = DspHeader::parse(&left)?;
        let rh = DspHeader::parse(&right)?;
        let num_samples = lh.num_samples.min(rh.num_samples);
        let loop_frame = if e.looping { e.loop_byte_off / FRAME_BYTES as u32 } else { 0 };
        let data_size = 4u64 + left.len() as u64 + right.len() as u64;
        out.write_all(&(left.len() as u32).to_le_bytes())?;
        out.write_all(&left)?;
        out.write_all(&right)?;
        entries.push(PackEntry {
            song_id: e.song_id,
            kind: KIND_DSP,
            volume: e.volume,
            looping: e.looping,
            sample_rate: lh.sample_rate,
            num_samples,
            loop_frame,
            data_offset: cursor,
            data_size,
        });
        cursor += data_size;
    }

    for e in &thp_entries {
        let file_off = e.file_off;
        let file_size = u64::from(e.file_size);
        let mut reader = |off: u64, dst: &mut [u8]| disc.read_at(off, dst);
        let audio = read_thp_audio(&mut reader, file_off, file_size)?;
        let pkt_count = audio.packets.len() as u32;
        let data_size = 4u64 + u64::from(pkt_count) * PACKET_HDR_LEN as u64 + audio.adpcm.len() as u64;
        out.write_all(&pkt_count.to_le_bytes())?;
        for p in &audio.packets {
            let mut rec = [0u8; PACKET_HDR_LEN];
            rec[0..4].copy_from_slice(&p.num_samples.to_le_bytes());
            for i in 0..16 {
                rec[4 + i * 2..6 + i * 2].copy_from_slice(&p.coefs_l[i].to_le_bytes());
                rec[36 + i * 2..38 + i * 2].copy_from_slice(&p.coefs_r[i].to_le_bytes());
            }
            rec[68..70].copy_from_slice(&p.yn1_l.to_le_bytes());
            rec[70..72].copy_from_slice(&p.yn2_l.to_le_bytes());
            rec[72..74].copy_from_slice(&p.yn1_r.to_le_bytes());
            rec[74..76].copy_from_slice(&p.yn2_r.to_le_bytes());
            rec[76..80].copy_from_slice(&p.chan_size.to_le_bytes());
            out.write_all(&rec)?;
        }
        out.write_all(&audio.adpcm)?;
        entries.push(PackEntry {
            song_id: e.song_id,
            kind: KIND_THP,
            volume: e.volume,
            looping: false,
            sample_rate: audio.sample_rate,
            num_samples: audio.num_samples,
            loop_frame: 0,
            data_offset: cursor,
            data_size,
        });
        cursor += data_size;
    }

    // Write final header & directory.
    out.seek(SeekFrom::Start(0))?;
    let mut header = [0u8; HEADER_LEN];
    header[0..8].copy_from_slice(PACK_MAGIC);
    header[8..14].copy_from_slice(&disc.game_id);
    header[14..16].copy_from_slice(&(entries.len() as u16).to_le_bytes());
    out.write_all(&header)?;
    for e in &entries {
        let mut rec = [0u8; ENTRY_LEN];
        rec[0..2].copy_from_slice(&e.song_id.to_le_bytes());
        rec[2] = e.kind;
        rec[3] = e.volume;
        rec[4] = u8::from(e.looping);
        rec[8..12].copy_from_slice(&e.sample_rate.to_le_bytes());
        rec[12..16].copy_from_slice(&e.num_samples.to_le_bytes());
        rec[16..20].copy_from_slice(&e.loop_frame.to_le_bytes());
        rec[24..32].copy_from_slice(&e.data_offset.to_le_bytes());
        rec[32..40].copy_from_slice(&e.data_size.to_le_bytes());
        out.write_all(&rec)?;
    }
    out.flush()?;
    Ok(())
}

/// Lazy on-demand reader for a `.gcnbgm` audio-only pack.
pub(crate) struct PackReader {
    reader: Box<dyn ReadSeek>,
    file_size: u64,
    pub game_id: [u8; 6],
    entries: BTreeMap<u16, PackEntry>,
}

impl PackReader {
    pub fn open(mut reader: Box<dyn ReadSeek>) -> Result<Self, OpenError> {
        let file_size = reader.seek(SeekFrom::End(0))?;
        if file_size < HEADER_LEN as u64 {
            return Err(OpenError::InvalidFormat("audio pack truncated".into()));
        }
        reader.seek(SeekFrom::Start(0))?;
        let mut header = [0u8; HEADER_LEN];
        reader.read_exact(&mut header)?;
        if &header[0..8] != PACK_MAGIC {
            return Err(OpenError::InvalidFormat("invalid audio pack magic".into()));
        }
        let mut game_id = [0u8; 6];
        game_id.copy_from_slice(&header[8..14]);
        if !is_transmission_game_id(&game_id) {
            return Err(OpenError::UnsupportedGame(game_id));
        }
        let count = u16::from_le_bytes([header[14], header[15]]) as usize;
        if count == 0 || count > 256 || (HEADER_LEN + count * ENTRY_LEN) as u64 > file_size {
            return Err(OpenError::InvalidFormat("invalid audio pack directory".into()));
        }
        let mut entries = BTreeMap::new();
        let mut rec = [0u8; ENTRY_LEN];
        for _ in 0..count {
            reader.read_exact(&mut rec)?;
            let song_id = u16::from_le_bytes([rec[0], rec[1]]);
            let kind = rec[2];
            let volume = rec[3];
            let looping = rec[4] != 0;
            let sample_rate = u32::from_le_bytes(rec[8..12].try_into().unwrap());
            let num_samples = u32::from_le_bytes(rec[12..16].try_into().unwrap());
            let loop_frame = u32::from_le_bytes(rec[16..20].try_into().unwrap());
            let data_offset = u64::from_le_bytes(rec[24..32].try_into().unwrap());
            let data_size = u64::from_le_bytes(rec[32..40].try_into().unwrap());
            if data_offset.checked_add(data_size).is_none_or(|end| end > file_size)
                || data_size < 4
                || data_size > 32 * 1024 * 1024
                || (kind != KIND_DSP && kind != KIND_THP)
                || sample_rate == 0
                || sample_rate > 192_000
                || num_samples == 0
                || song_id > crate::SONG_ENDING
            {
                return Err(OpenError::InvalidFormat("invalid audio pack entry metadata".into()));
            }
            if entries
                .insert(
                    song_id,
                    PackEntry {
                        song_id,
                        kind,
                        volume,
                        looping,
                        sample_rate,
                        num_samples,
                        loop_frame,
                        data_offset,
                        data_size,
                    },
                )
                .is_some()
            {
                return Err(OpenError::InvalidFormat(format!("duplicate song_id {song_id} in audio pack")));
            }
        }
        if entries.is_empty() {
            return Err(OpenError::InvalidFormat("audio pack contains no playable tracks".into()));
        }
        Ok(Self {
            reader,
            file_size,
            game_id,
            entries,
        })
    }

    pub fn track_infos(&self) -> Vec<(u16, TrackInfo)> {
        self.entries
            .values()
            .map(|e| {
                let kind = if e.kind == KIND_THP { TrackKind::Thp } else { TrackKind::Dsp };
                (
                    e.song_id,
                    TrackInfo {
                        kind,
                        looping: e.looping,
                        volume: e.volume,
                    },
                )
            })
            .collect()
    }
}

impl TrackSource for PackReader {
    fn load_track(&mut self, song_id: u16) -> Result<TrackData, OpenError> {
        let Some(&e) = self.entries.get(&song_id) else {
            return Err(OpenError::InvalidFormat(format!("track {song_id} not in pack")));
        };
        if e.data_offset.checked_add(e.data_size).is_none_or(|end| end > self.file_size) || e.data_size > 32 * 1024 * 1024 {
            return Err(OpenError::InvalidFormat("audio pack payload out of range".into()));
        }
        self.reader.seek(SeekFrom::Start(e.data_offset))?;
        let mut payload = vec![0u8; e.data_size as usize];
        self.reader.read_exact(&mut payload)?;

        match e.kind {
            KIND_DSP => {
                if payload.len() < 4 {
                    return Err(OpenError::InvalidFormat("truncated DSP pack entry".into()));
                }
                let left_len = u32::from_le_bytes(payload[0..4].try_into().unwrap()) as usize;
                let left_end = 4usize.checked_add(left_len).filter(|&end| end <= payload.len()).ok_or_else(|| {
                    OpenError::InvalidFormat("invalid DSP left length in pack".into())
                })?;
                let left = &payload[4..left_end];
                let right = &payload[left_end..];
                TrackData::from_dsp_pair(left, right, e.volume, e.looping, e.loop_frame * FRAME_BYTES as u32)
            }
            KIND_THP => {
                if payload.len() < 4 {
                    return Err(OpenError::InvalidFormat("truncated THP pack entry".into()));
                }
                let pkt_count = u32::from_le_bytes(payload[0..4].try_into().unwrap()) as usize;
                let hdrs_end = 4usize
                    .checked_add(pkt_count.saturating_mul(PACKET_HDR_LEN))
                    .filter(|&end| end <= payload.len())
                    .ok_or_else(|| OpenError::InvalidFormat("invalid THP packet table in pack".into()))?;
                let adpcm = payload[hdrs_end..].to_vec();
                let mut packets = Vec::with_capacity(pkt_count);
                let mut adpcm_off = 0u32;
                for chunk in payload[4..hdrs_end].chunks_exact(PACKET_HDR_LEN) {
                    let num_samples = u32::from_le_bytes(chunk[0..4].try_into().unwrap());
                    let mut coefs_l = [0i16; 16];
                    let mut coefs_r = [0i16; 16];
                    for i in 0..16 {
                        coefs_l[i] = i16::from_le_bytes([chunk[4 + i * 2], chunk[5 + i * 2]]);
                        coefs_r[i] = i16::from_le_bytes([chunk[36 + i * 2], chunk[37 + i * 2]]);
                    }
                    let yn1_l = i16::from_le_bytes([chunk[68], chunk[69]]);
                    let yn2_l = i16::from_le_bytes([chunk[70], chunk[71]]);
                    let yn1_r = i16::from_le_bytes([chunk[72], chunk[73]]);
                    let yn2_r = i16::from_le_bytes([chunk[74], chunk[75]]);
                    let chan_size = u32::from_le_bytes(chunk[76..80].try_into().unwrap());
                    let needed = u64::from(adpcm_off) + u64::from(chan_size) * 2;
                    if needed > adpcm.len() as u64 {
                        return Err(OpenError::InvalidFormat("THP pack ADPCM offset out of bounds".into()));
                    }
                    packets.push(ThpPacketHeader {
                        num_samples,
                        coefs_l,
                        coefs_r,
                        yn1_l,
                        yn2_l,
                        yn1_r,
                        yn2_r,
                        adpcm_offset: adpcm_off,
                        chan_size,
                    });
                    adpcm_off = needed as u32;
                }
                Ok(TrackData::ThpStereo {
                    sample_rate: e.sample_rate,
                    num_samples: e.num_samples,
                    volume: e.volume,
                    packets,
                    adpcm,
                })
            }
            _ => Err(OpenError::InvalidFormat(format!("unknown audio pack track kind {}", e.kind))),
        }
    }
}

/// Helper for tests and pack verification: build a minimal valid `.dsp` buffer.
#[cfg(test)]
pub(crate) fn synthetic_dsp_bytes(sample_rate: u32, frames: &[[u8; FRAME_BYTES]], coefs: [i16; 16]) -> Vec<u8> {
    let num_samples = (frames.len() * crate::dsp::SAMPLES_PER_FRAME) as u32;
    let mut out = vec![0u8; crate::dsp::HEADER_SIZE + frames.len() * FRAME_BYTES];
    out[0..4].copy_from_slice(&num_samples.to_be_bytes());
    out[4..8].copy_from_slice(&(frames.len() as u32 * 16).to_be_bytes());
    out[8..12].copy_from_slice(&sample_rate.to_be_bytes());
    for (i, &c) in coefs.iter().enumerate() {
        out[0x1C + i * 2..0x1E + i * 2].copy_from_slice(&c.to_be_bytes());
    }
    for (i, f) in frames.iter().enumerate() {
        let off = crate::dsp::HEADER_SIZE + i * FRAME_BYTES;
        out[off..off + FRAME_BYTES].copy_from_slice(f);
    }
    out
}
