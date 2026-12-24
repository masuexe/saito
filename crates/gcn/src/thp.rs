//! Nintendo GameCube THP v1.1 audio-only reader.
//!
//! Walks THP frame headers and reads **only** the stereo DSP ADPCM audio packets,
//! completely skipping every JPEG video payload.

use crate::disc::OpenError;

const THP_HEADER_SIZE: usize = 0x30;
const THP_FRAME_HEADER_SIZE: usize = 16;
const THP_AUDIO_HEADER_SIZE: usize = 80;
/// Cap total audio ADPCM payload per THP file to guard against corrupt headers (32 MiB).
const MAX_THP_AUDIO_BYTES: usize = 32 * 1024 * 1024;
/// Cap frame count to guard against corrupt headers (1 hour at 60 fps).
const MAX_THP_FRAMES: u32 = 216_000;

/// Metadata for one stereo THP audio packet (~33 ms / ~1600 samples at 48 kHz).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThpPacketHeader {
    pub num_samples: u32,
    pub coefs_l: [i16; 16],
    pub coefs_r: [i16; 16],
    pub yn1_l: i16,
    pub yn2_l: i16,
    pub yn1_r: i16,
    pub yn2_r: i16,
    /// Byte offset of left-channel ADPCM data inside `ThpAudio::adpcm` (right channel
    /// immediately follows at `adpcm_offset + chan_size`).
    pub adpcm_offset: u32,
    pub chan_size: u32,
}

/// Extracted stereo audio stream from a `.thp` movie (video frames omitted).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThpAudio {
    pub sample_rate: u32,
    pub num_samples: u32,
    pub packets: Vec<ThpPacketHeader>,
    pub adpcm: Vec<u8>,
}

/// Lightweight header-only metadata parsed without scanning video/audio frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThpInfo {
    pub sample_rate: u32,
    pub num_samples: u32,
    pub num_frames: u32,
    pub first_frame_size: u32,
    pub first_frame_offset: u32,
    pub has_video: bool,
}

fn be_u32(bytes: &[u8], off: usize) -> u32 {
    u32::from_be_bytes(bytes[off..off + 4].try_into().unwrap())
}

fn be_i16(bytes: &[u8], off: usize) -> i16 {
    i16::from_be_bytes([bytes[off], bytes[off + 1]])
}

/// Read only the THP file header and component table (~100 bytes) to verify the
/// file contains stereo audio and retrieve its frame chain start.
pub fn read_thp_info(
    read_at: &mut dyn FnMut(u64, &mut [u8]) -> Result<(), OpenError>,
    file_off: u64,
    file_size: u64,
) -> Result<ThpInfo, OpenError> {
    if file_size < THP_HEADER_SIZE as u64 {
        return Err(OpenError::InvalidFormat("THP file truncated".into()));
    }
    let mut hdr = [0u8; THP_HEADER_SIZE];
    read_at(file_off, &mut hdr)?;
    if &hdr[0..4] != b"THP\0" {
        return Err(OpenError::InvalidFormat("invalid THP magic".into()));
    }
    let version = be_u32(&hdr, 0x04);
    let num_frames = be_u32(&hdr, 0x14);
    let first_frame_size = be_u32(&hdr, 0x18);
    let comp_info_offset = be_u32(&hdr, 0x20);
    let first_frame_offset = be_u32(&hdr, 0x28);
    if num_frames == 0 || num_frames > MAX_THP_FRAMES {
        return Err(OpenError::InvalidFormat(format!("invalid THP frame count {num_frames}")));
    }
    if u64::from(comp_info_offset) + 20 > file_size {
        return Err(OpenError::InvalidFormat("THP component table out of range".into()));
    }

    let mut comp_hdr = [0u8; 20];
    read_at(file_off + u64::from(comp_info_offset), &mut comp_hdr)?;
    let num_components = be_u32(&comp_hdr, 0).min(16) as usize;
    let mut pos = u64::from(comp_info_offset) + 20;
    let mut has_video = false;
    let mut audio_rate = 0u32;
    let mut audio_samples = 0u32;
    let mut has_audio = false;

    for i in 0..num_components {
        match comp_hdr[4 + i] {
            0 => {
                // Video component: 8 bytes in v1.0, 12 bytes in v1.1+
                let size = if version >= 0x0001_1000 { 12 } else { 8 };
                pos += size;
                has_video = true;
            }
            1 => {
                // Audio component: 12 bytes in v1.0, 16 bytes in v1.1+
                let size = if version >= 0x0001_1000 { 16 } else { 12 };
                if pos + size > file_size {
                    return Err(OpenError::InvalidFormat("THP audio component truncated".into()));
                }
                let mut abuf = [0u8; 16];
                read_at(file_off + pos, &mut abuf[..size as usize])?;
                let channels = be_u32(&abuf, 0);
                let sample_rate = be_u32(&abuf, 4);
                let num_samples = be_u32(&abuf, 8);
                if channels != 2 || sample_rate == 0 || sample_rate > 192_000 {
                    return Err(OpenError::InvalidFormat(format!(
                        "unsupported THP audio (ch={channels}, rate={sample_rate})"
                    )));
                }
                audio_rate = sample_rate;
                audio_samples = num_samples;
                has_audio = true;
                pos += size;
            }
            _ => break,
        }
    }
    if !has_audio {
        return Err(OpenError::InvalidFormat("THP file has no audio track".into()));
    }
    Ok(ThpInfo {
        sample_rate: audio_rate,
        num_samples: audio_samples,
        num_frames,
        first_frame_size,
        first_frame_offset,
        has_video,
    })
}

/// Extract all stereo DSP ADPCM audio packets from a `.thp` file, skipping every
/// JPEG video payload.
pub fn read_thp_audio(
    read_at: &mut dyn FnMut(u64, &mut [u8]) -> Result<(), OpenError>,
    file_off: u64,
    file_size: u64,
) -> Result<ThpAudio, OpenError> {
    let info = read_thp_info(read_at, file_off, file_size)?;
    let mut packets = Vec::with_capacity(info.num_frames as usize);
    let mut adpcm = Vec::new();
    let mut total_samples = 0u64;

    let mut frame_off = u64::from(info.first_frame_offset);
    let mut frame_size = u64::from(info.first_frame_size);
    let mut fhdr = [0u8; THP_FRAME_HEADER_SIZE];
    let mut ahdr = [0u8; THP_AUDIO_HEADER_SIZE];

    for _ in 0..info.num_frames {
        let hdr_len = if info.has_video { 16u64 } else { 12u64 };
        if frame_size < hdr_len || frame_off.checked_add(frame_size).is_none_or(|end| end > file_size) {
            return Err(OpenError::InvalidFormat("THP frame bounds out of range".into()));
        }
        read_at(file_off + frame_off, &mut fhdr[..hdr_len as usize])?;
        let next_frame_size = u64::from(be_u32(&fhdr, 0));
        let (video_size, audio_size) = if info.has_video {
            (u64::from(be_u32(&fhdr, 8)), u64::from(be_u32(&fhdr, 12)))
        } else {
            (0u64, u64::from(be_u32(&fhdr, 8)))
        };

        if audio_size >= THP_AUDIO_HEADER_SIZE as u64 {
            let audio_off = frame_off + hdr_len + video_size;
            if audio_off.checked_add(audio_size).is_none_or(|end| end > frame_off + frame_size) {
                return Err(OpenError::InvalidFormat("THP audio packet exceeds frame size".into()));
            }
            read_at(file_off + audio_off, &mut ahdr)?;
            let chan_size = be_u32(&ahdr, 0);
            let num_samples = be_u32(&ahdr, 4);
            let needed = u64::from(chan_size).saturating_mul(2);
            if u64::from(THP_AUDIO_HEADER_SIZE as u32) + needed > audio_size {
                return Err(OpenError::InvalidFormat("THP audio channel size exceeds packet".into()));
            }
            let payload_len = needed as usize;
            if adpcm.len().saturating_add(payload_len) > MAX_THP_AUDIO_BYTES {
                return Err(OpenError::InvalidFormat("THP audio stream exceeds size cap".into()));
            }
            let adpcm_offset = adpcm.len() as u32;
            adpcm.resize(adpcm.len() + payload_len, 0);
            read_at(
                file_off + audio_off + THP_AUDIO_HEADER_SIZE as u64,
                &mut adpcm[adpcm_offset as usize..],
            )?;

            let mut coefs_l = [0i16; 16];
            let mut coefs_r = [0i16; 16];
            for i in 0..16 {
                coefs_l[i] = be_i16(&ahdr, 8 + i * 2);
                coefs_r[i] = be_i16(&ahdr, 40 + i * 2);
            }
            let yn1_l = be_i16(&ahdr, 72);
            let yn2_l = be_i16(&ahdr, 74);
            let yn1_r = be_i16(&ahdr, 76);
            let yn2_r = be_i16(&ahdr, 78);

            if num_samples > 0 && chan_size >= 8 {
                total_samples += u64::from(num_samples);
                packets.push(ThpPacketHeader {
                    num_samples,
                    coefs_l,
                    coefs_r,
                    yn1_l,
                    yn2_l,
                    yn1_r,
                    yn2_r,
                    adpcm_offset,
                    chan_size,
                });
            }
        }
        frame_off += frame_size;
        frame_size = next_frame_size;
    }

    if packets.is_empty() || total_samples == 0 {
        return Err(OpenError::InvalidFormat("THP contains no decodable audio frames".into()));
    }
    Ok(ThpAudio {
        sample_rate: info.sample_rate,
        num_samples: total_samples.min(u64::from(u32::MAX)) as u32,
        packets,
        adpcm,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_thp_audio_and_skips_video_payload() {
        // Construct a minimal 1-frame THP v1.1 with 32 bytes of dummy video + 1 stereo ADPCM frame.
        let mut buf = vec![0u8; 0x30];
        buf[0..4].copy_from_slice(b"THP\0");
        buf[4..8].copy_from_slice(&0x0001_1000u32.to_be_bytes());
        buf[0x14..0x18].copy_from_slice(&1u32.to_be_bytes()); // num_frames
        let comp_off = 0x30u32;
        buf[0x20..0x24].copy_from_slice(&comp_off.to_be_bytes());

        // Component info: 2 components (video=0, audio=1)
        buf.extend_from_slice(&2u32.to_be_bytes());
        let mut types = [0xFFu8; 16];
        types[0] = 0;
        types[1] = 1;
        buf.extend_from_slice(&types);
        // Video comp (12 bytes)
        buf.extend_from_slice(&[0u8; 12]);
        // Audio comp (16 bytes): 2 ch, 48000 Hz, 14 samples, 1 data block
        buf.extend_from_slice(&2u32.to_be_bytes());
        buf.extend_from_slice(&48_000u32.to_be_bytes());
        buf.extend_from_slice(&14u32.to_be_bytes());
        buf.extend_from_slice(&1u32.to_be_bytes());

        let first_frame_off = buf.len() as u32;
        let video_len = 32u32;
        let audio_len = (THP_AUDIO_HEADER_SIZE + 16) as u32; // 8B L + 8B R
        let frame_len = 16 + video_len + audio_len;
        buf[0x18..0x1C].copy_from_slice(&frame_len.to_be_bytes());
        buf[0x28..0x2C].copy_from_slice(&first_frame_off.to_be_bytes());

        // Frame header
        buf.extend_from_slice(&0u32.to_be_bytes()); // next_size
        buf.extend_from_slice(&0u32.to_be_bytes()); // prev_size
        buf.extend_from_slice(&video_len.to_be_bytes());
        buf.extend_from_slice(&audio_len.to_be_bytes());
        // Dummy JPEG video bytes (must be skipped)
        buf.extend_from_slice(&[0xDEu8; 32]);
        // Audio header (80 bytes)
        let mut ahdr = [0u8; THP_AUDIO_HEADER_SIZE];
        ahdr[0..4].copy_from_slice(&8u32.to_be_bytes()); // chan_size
        ahdr[4..8].copy_from_slice(&14u32.to_be_bytes()); // num_samples
        ahdr[8..10].copy_from_slice(&2048i16.to_be_bytes()); // coefs_l[0]
        ahdr[40..42].copy_from_slice(&2048i16.to_be_bytes()); // coefs_r[0]
        buf.extend_from_slice(&ahdr);
        buf.extend_from_slice(&[0x00, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]); // L frame
        buf.extend_from_slice(&[0x00, 0xF0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]); // R frame

        let len = buf.len() as u64;
        let mut reader = |off: u64, dst: &mut [u8]| {
            let start = off as usize;
            dst.copy_from_slice(&buf[start..start + dst.len()]);
            Ok(())
        };
        let audio = read_thp_audio(&mut reader, 0, len).unwrap();
        assert_eq!(audio.sample_rate, 48_000);
        assert_eq!(audio.num_samples, 14);
        assert_eq!(audio.packets.len(), 1);
        assert_eq!(audio.adpcm.len(), 16);
    }
}
