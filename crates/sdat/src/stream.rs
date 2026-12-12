//! Block-interleaved Nitro STRM music. Each IMA block begins with its own
//! predictor and step index, including the shorter final block.

use crate::parse::{Error, decode_ima, err, rd16, rd32};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stream {
    channels: [Arc<[i16]>; 2],
    sample_rate: u16,
    loop_start: Option<usize>,
    volume: u8,
}

impl Stream {
    pub fn is_looping(&self) -> bool {
        self.loop_start.is_some()
    }

    pub(crate) fn read(file: &[u8], volume: u8) -> Result<Self, Error> {
        if file.len() < 0x68 || &file[..4] != b"STRM" || &file[0x10..0x14] != b"HEAD" || &file[0x60..0x64] != b"DATA" {
            return Err(err("invalid STRM header"));
        }
        let encoding = file[0x18];
        let channels = file[0x1a] as usize;
        let sample_rate = rd16(file, 0x1c)?;
        let word = |at| rd32(file, at).map(|n| n as usize);
        let loop_start = (file[0x19] != 0).then_some(word(0x20)?);
        let frames = word(0x24)?;
        let start = word(0x28)?;
        let blocks = word(0x2c)?;
        let block_len = word(0x30)?;
        let block_frames = word(0x34)?;
        let tail_len = word(0x38)?;
        let tail_frames = word(0x3c)?;
        if !(1..=2).contains(&channels) || sample_rate == 0 || frames == 0 || loop_start.is_some_and(|n| n >= frames) {
            return Err(err("invalid STRM channel count, rate or loop"));
        }
        let data = file
            .get(start..)
            .filter(|_| start >= 0x68)
            .ok_or_else(|| err("invalid STRM data offset"))?;
        // Check all sizes before allocation, also on 32-bit hosts.
        let total = |regular: usize, last: usize| blocks.checked_sub(1)?.checked_mul(regular)?.checked_add(last);
        if block_len == 0
            || tail_len == 0
            || total(block_len, tail_len)
                .and_then(|n| n.checked_mul(channels))
                .is_none_or(|n| n > data.len())
            || total(block_frames, tail_frames) != Some(frames)
            || frames > data.len().saturating_mul(2) / channels
        {
            return Err(err("inconsistent STRM block sizes"));
        }
        let mut samples = [Vec::with_capacity(frames), Vec::new()];
        if channels == 2 {
            samples[1].reserve(frames);
        }
        let mut cursor = 0;
        for i in 0..blocks {
            let (len, count) = if i == blocks - 1 {
                (tail_len, tail_frames)
            } else {
                (block_len, block_frames)
            };
            for out in samples.iter_mut().take(channels) {
                let block = &data[cursor..cursor + len];
                cursor += len;
                let before = out.len();
                match encoding {
                    0 => out.extend(block.iter().map(|&x| (x as i8 as i16) << 8)),
                    1 => out.extend(block.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]))),
                    2 => decode_ima(block, out)?,
                    _ => return Err(err("unsupported STRM encoding")),
                }
                if out.len() - before < count {
                    return Err(err("truncated STRM block"));
                }
                // The final byte of an odd-length ADPCM block contains a spare nibble.
                out.truncate(before + count);
            }
        }
        let [left, right] = samples;
        let left: Arc<[i16]> = left.into();
        let right = if channels == 1 { left.clone() } else { right.into() };
        Ok(Self {
            channels: [left, right],
            sample_rate,
            loop_start,
            volume,
        })
    }

    /// Render from the seekable cursor. False when a one-shot has finished.
    pub(crate) fn render(&self, pos: &mut f64, speed: f64, gain: f32, count: usize, out: &mut Vec<[f32; 2]>) -> bool {
        let gain = gain * self.volume.min(127) as f32 / (127.0 * 32768.0);
        let step = self.sample_rate as f64 * speed / crate::OUT_RATE as f64;
        let len = self.channels[0].len();
        for i in 0..count {
            let frame = *pos as usize;
            let frac = (*pos - frame as f64) as f32;
            let next = if frame + 1 < len { frame + 1 } else { self.loop_start.unwrap_or(frame) };
            out.push(self.channels.each_ref().map(|samples| {
                let a = samples[frame] as f32;
                (a + frac * (samples[next] as f32 - a)) * gain
            }));
            *pos += step;
            if *pos >= len as f64 {
                let Some(start) = self.loop_start else {
                    out.resize(out.len() + count - i - 1, [0.0, 0.0]);
                    return false;
                };
                *pos = start as f64 + (*pos - len as f64) % (len - start) as f64;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_file() -> Vec<u8> {
        let mut file = vec![0; 0x68];
        file[..4].copy_from_slice(b"STRM");
        file[0x10..0x14].copy_from_slice(b"HEAD");
        file[0x60..0x64].copy_from_slice(b"DATA");
        file[0x18..0x1b].copy_from_slice(&[2, 1, 2]);
        file[0x1c..0x1e].copy_from_slice(&(crate::OUT_RATE as u16).to_le_bytes());
        for (i, field) in [2u32, 5, 0x68, 2, 6, 4, 5, 1].into_iter().enumerate() {
            file[0x20 + i * 4..0x24 + i * 4].copy_from_slice(&field.to_le_bytes());
        }
        for (i, initial) in [1000i16, -1000, 2000, -2000].into_iter().enumerate() {
            file.extend_from_slice(&initial.to_le_bytes());
            file.extend_from_slice(&[0, 0, 0]);
            if i < 2 {
                file.push(0);
            }
        }
        file
    }

    #[test]
    fn stereo_blocks_reset_predictors_and_loop_at_the_requested_sample() {
        let file = test_file();
        let stream = Stream::read(&file, 127).unwrap();
        let (mut pos, mut out) = (0.0, vec![]);
        assert!(stream.render(&mut pos, 1.0, 1.0, 9, &mut out));
        let frames = out.iter().map(|s| s.map(|v| (v * 32768.0) as i16)).collect::<Vec<_>>();
        assert_eq!(frames[0], [1000, -1000]);
        assert_eq!(frames[4], [2000, -2000]);
        assert_eq!(frames[5..8], frames[2..5]);
        assert_eq!(frames[8], frames[2]);
    }

    #[test]
    fn one_shot_stops_and_bad_sizes_are_rejected() {
        let mut file = test_file();
        file[0x19] = 0;
        let stream = Stream::read(&file, 127).unwrap();
        let mut out = vec![];
        assert!(!stream.render(&mut 0.0, 1.0, 1.0, 7, &mut out));
        assert_eq!(out[5..], [[0.0, 0.0]; 2]);
        for end in 0..file.len() {
            assert!(Stream::read(&file[..end], 127).is_err(), "{end}");
        }
        for pos in [0x24, 0x28, 0x2c, 0x30, 0x34, 0x38, 0x3c] {
            let mut invalid = file.clone();
            invalid[pos..pos + 4].fill(0xff);
            assert!(Stream::read(&invalid, 127).is_err());
        }
    }
}
