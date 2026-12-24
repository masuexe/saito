//! Nintendo GameCube standard DSP ADPCM (`0x60`-byte header + 8-byte / 14-sample frames).

use crate::disc::OpenError;

/// Size of a standard Nintendo GameCube `.dsp` header in bytes.
pub const HEADER_SIZE: usize = 0x60;
/// Size of one DSP ADPCM frame in bytes (1 header byte + 7 packed nibble bytes).
pub const FRAME_BYTES: usize = 8;
/// Number of decoded PCM samples produced by one 8-byte DSP ADPCM frame.
pub const SAMPLES_PER_FRAME: usize = 14;

/// Parsed standard GameCube `.dsp` header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DspHeader {
    pub num_samples: u32,
    pub num_nibbles: u32,
    pub sample_rate: u32,
    pub loop_flag: u16,
    pub format: u16,
    pub coefs: [i16; 16],
    pub init_yn1: i16,
    pub init_yn2: i16,
}

impl DspHeader {
    /// Parse a big-endian 96-byte GameCube `.dsp` header.
    pub fn parse(bytes: &[u8]) -> Result<Self, OpenError> {
        if bytes.len() < HEADER_SIZE {
            return Err(OpenError::InvalidFormat("DSP header shorter than 0x60 bytes".into()));
        }
        let num_samples = u32::from_be_bytes(bytes[0x00..0x04].try_into().unwrap());
        let num_nibbles = u32::from_be_bytes(bytes[0x04..0x08].try_into().unwrap());
        let sample_rate = u32::from_be_bytes(bytes[0x08..0x0C].try_into().unwrap());
        let loop_flag = u16::from_be_bytes(bytes[0x0C..0x0E].try_into().unwrap());
        let format = u16::from_be_bytes(bytes[0x0E..0x10].try_into().unwrap());
        if format != 0 {
            return Err(OpenError::InvalidFormat(format!("unsupported DSP format {format}")));
        }
        if sample_rate == 0 || sample_rate > 192_000 || num_samples == 0 {
            return Err(OpenError::InvalidFormat(format!(
                "invalid DSP header (rate={sample_rate}, samples={num_samples})"
            )));
        }
        let mut coefs = [0i16; 16];
        for (i, slot) in coefs.iter_mut().enumerate() {
            let off = 0x1C + i * 2;
            *slot = i16::from_be_bytes([bytes[off], bytes[off + 1]]);
        }
        let init_yn1 = i16::from_be_bytes([bytes[0x3E], bytes[0x3F]]);
        let init_yn2 = i16::from_be_bytes([bytes[0x40], bytes[0x41]]);
        Ok(Self {
            num_samples,
            num_nibbles,
            sample_rate,
            loop_flag,
            format,
            coefs,
            init_yn1,
            init_yn2,
        })
    }
}

/// Decode one 8-byte GameCube DSP ADPCM frame into 14 signed 16-bit PCM samples,
/// updating the running history `(yn1, yn2)`.
#[inline]
pub fn decode_frame(
    frame: &[u8; FRAME_BYTES],
    coefs: &[i16; 16],
    yn1: &mut i16,
    yn2: &mut i16,
    out: &mut [i16; SAMPLES_PER_FRAME],
) {
    let header = frame[0];
    let scale = 1i32 << (header & 0x0F);
    let pred = ((header >> 4) & 0x07) as usize;
    let c1 = i32::from(coefs[pred * 2]);
    let c2 = i32::from(coefs[pred * 2 + 1]);

    let mut y1 = i32::from(*yn1);
    let mut y2 = i32::from(*yn2);
    let mut idx = 0usize;
    for &byte in &frame[1..] {
        for nib_raw in [(byte >> 4) & 0x0F, byte & 0x0F] {
            let nib = if nib_raw >= 8 { i32::from(nib_raw) - 16 } else { i32::from(nib_raw) };
            let sample = (((nib * scale) << 11) + 1024 + c1 * y1 + c2 * y2) >> 11;
            let clamped = sample.clamp(-32_768, 32_767);
            y2 = y1;
            y1 = clamped;
            out[idx] = clamped as i16;
            idx += 1;
        }
    }
    *yn1 = y1 as i16;
    *yn2 = y2 as i16;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_dsp_frame_with_predictor_and_clamping() {
        let mut coefs = [0i16; 16];
        // Predictor 0: c1 = 2048 (1.0), c2 = 0.0
        coefs[0] = 2048;
        coefs[1] = 0;
        // scale = 1 << 2 = 4; nibbles: +1, +1, -1, 0, ...
        let frame = [0x02, 0x11, 0xF0, 0x00, 0x00, 0x00, 0x00, 0x00];
        let (mut yn1, mut yn2) = (0i16, 0i16);
        let mut out = [0i16; 14];
        decode_frame(&frame, &coefs, &mut yn1, &mut yn2, &mut out);
        assert_eq!(out[0], 4);
        assert_eq!(out[1], 8);
        assert_eq!(out[2], 4);
        assert_eq!(out[3], 4);
        assert_eq!(yn1, 4);
        assert_eq!(yn2, 4);
    }

    #[test]
    fn rejects_invalid_dsp_headers() {
        let mut raw = [0u8; HEADER_SIZE];
        assert!(DspHeader::parse(&raw[..0x20]).is_err());
        assert!(DspHeader::parse(&raw).is_err()); // zero rate/samples
        raw[0..4].copy_from_slice(&14u32.to_be_bytes());
        raw[8..12].copy_from_slice(&32_000u32.to_be_bytes());
        raw[0x0E..0x10].copy_from_slice(&1u16.to_be_bytes()); // bad format
        assert!(DspHeader::parse(&raw).is_err());
        raw[0x0E..0x10].copy_from_slice(&0u16.to_be_bytes());
        raw[0x3C..0x3E].copy_from_slice(&0x0012u16.to_be_bytes()); // initial ps
        raw[0x3E..0x40].copy_from_slice(&1234i16.to_be_bytes()); // init_yn1
        raw[0x40..0x42].copy_from_slice(&(-567i16).to_be_bytes()); // init_yn2
        raw[0x42..0x44].copy_from_slice(&0x0099u16.to_be_bytes()); // loop ps (must not bleed into yn2)
        let hdr = DspHeader::parse(&raw).unwrap();
        assert_eq!(hdr.sample_rate, 32_000);
        assert_eq!(hdr.num_samples, 14);
        assert_eq!(hdr.init_yn1, 1234);
        assert_eq!(hdr.init_yn2, -567);
    }
}
