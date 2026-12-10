//! Legacy Collection animated menu backdrop video player with live UI-color tinting (S-279).
//!
//! Streams the looping H.264 MP4 (`0x49849547`) directly out of `launcher/data/v1.dat`,
//! `launcher/data/v2.dat`, or a standalone `backdrop.mp4` on a background thread using OpenH264,
//! downsamples each 1920×1080 YUV420p frame 4×4 to 480×270 (the source video is soft bokeh),
//! and applies a fast 3×3 hue-rotation + ground-tint matrix on the UI thread whenever a new frame
//! arrives or the active `Look` color changes.

use saito_extract::BackdropSource;
use saito_ui::Look;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

/// Source video's dominant cyan-blue ring hue in degrees (measured on `0x49849547`).
const SOURCE_BASE_HUE_DEG: f32 = 198.0;

/// Target color parameters derived from the active [`Look`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BackdropTint {
    /// Quantized target hue in degrees `[0, 360)`.
    pub hue_deg: i16,
    /// Quantized saturation `[0, 100]`.
    pub sat_pct: u8,
    /// Dark ground anchor RGB (from `look.ground_bottom`).
    pub ground: [u8; 3],
}

impl BackdropTint {
    /// Extract tint parameters from a resolved [`Look`].
    pub fn from_look(look: &Look) -> Self {
        let (h, s, _v) = rgb_to_hsv(look.cursor.red(), look.cursor.green(), look.cursor.blue());
        Self {
            hue_deg: (h.round() as i16).rem_euclid(360),
            sat_pct: (s * 100.0).round().clamp(0.0, 100.0) as u8,
            ground: [look.ground_bottom.red(), look.ground_bottom.green(), look.ground_bottom.blue()],
        }
    }
}

/// Fixed-point (Q10 = 1024) 3×3 RGB transform matrix for fast per-frame hue rotation and tinting.
#[derive(Clone, Copy, Debug)]
struct TintMatrix {
    m: [[i32; 3]; 3],
    ground: [i32; 3],
}

impl TintMatrix {
    fn from_tint(tint: BackdropTint) -> Self {
        let sat = tint.sat_pct as f32 / 100.0;
        let m_f = if sat < 0.16 {
            // Desaturated / silver palette: keep luminance, softly cool-tint toward ground.
            let s = sat / 0.16 * 0.25;
            saturation_matrix(s)
        } else {
            let delta_deg = (tint.hue_deg as f32) - SOURCE_BASE_HUE_DEG;
            let hue_m = hue_rotation_matrix(delta_deg.to_radians());
            let sat_scale = (0.75 + 0.35 * sat).clamp(0.75, 1.15);
            mat3_mul(saturation_matrix(sat_scale), hue_m)
        };
        let mut m = [[0i32; 3]; 3];
        for r in 0..3 {
            for c in 0..3 {
                m[r][c] = (m_f[r][c] * 1024.0).round() as i32;
            }
        }
        Self {
            m,
            ground: [tint.ground[0] as i32, tint.ground[1] as i32, tint.ground[2] as i32],
        }
    }

    #[inline]
    fn apply(&self, r: u8, g: u8, b: u8) -> Rgba8Pixel {
        let (ri, gi, bi) = (r as i32, g as i32, b as i32);
        let nr = ((self.m[0][0] * ri + self.m[0][1] * gi + self.m[0][2] * bi) >> 10).clamp(0, 255);
        let ng = ((self.m[1][0] * ri + self.m[1][1] * gi + self.m[1][2] * bi) >> 10).clamp(0, 255);
        let nb = ((self.m[2][0] * ri + self.m[2][1] * gi + self.m[2][2] * bi) >> 10).clamp(0, 255);
        // Blend 22% toward the active ground color and darken slightly so foreground UI text stays crisp.
        let out_r = ((nr * 68 + self.ground[0] * 22) / 100).clamp(0, 255) as u8;
        let out_g = ((ng * 68 + self.ground[1] * 22) / 100).clamp(0, 255) as u8;
        let out_b = ((nb * 68 + self.ground[2] * 22) / 100).clamp(0, 255) as u8;
        Rgba8Pixel { r: out_r, g: out_g, b: out_b, a: 255 }
    }
}

fn tint_rgb_frame(rgb: &[u8], width: u32, height: u32, tint: BackdropTint) -> SharedPixelBuffer<Rgba8Pixel> {
    let mat = TintMatrix::from_tint(tint);
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(width, height);
    let dst = buf.make_mut_slice();
    for (pixel, src) in dst.iter_mut().zip(rgb.chunks_exact(3)) {
        *pixel = mat.apply(src[0], src[1], src[2]);
    }
    buf
}

pub(crate) fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let h = if delta <= 1e-6 {
        0.0
    } else if (max - rf).abs() <= 1e-6 {
        60.0 * (((gf - bf) / delta).rem_euclid(6.0))
    } else if (max - gf).abs() <= 1e-6 {
        60.0 * (((bf - rf) / delta) + 2.0)
    } else {
        60.0 * (((rf - gf) / delta) + 4.0)
    };
    let s = if max <= 1e-6 { 0.0 } else { delta / max };
    (h, s, max)
}

/// Luminance-preserving 3×3 RGB hue rotation matrix (Rodrigues around the grey diagonal).
fn hue_rotation_matrix(rad: f32) -> [[f32; 3]; 3] {
    let c = rad.cos();
    let s = rad.sin();
    // Rec. 709 luma weights.
    const LUMA_R: f32 = 0.2126;
    const LUMA_G: f32 = 0.7152;
    const LUMA_B: f32 = 0.0722;
    [
        [
            LUMA_R + c * (1.0 - LUMA_R) + s * (-LUMA_R),
            LUMA_G + c * (-LUMA_G) + s * (-LUMA_G),
            LUMA_B + c * (-LUMA_B) + s * (1.0 - LUMA_B),
        ],
        [
            LUMA_R + c * (-LUMA_R) + s * 0.143,
            LUMA_G + c * (1.0 - LUMA_G) + s * 0.140,
            LUMA_B + c * (-LUMA_B) + s * (-0.283),
        ],
        [
            LUMA_R + c * (-LUMA_R) + s * (-(1.0 - LUMA_R)),
            LUMA_G + c * (-LUMA_G) + s * LUMA_G,
            LUMA_B + c * (1.0 - LUMA_B) + s * LUMA_B,
        ],
    ]
}

fn saturation_matrix(sat: f32) -> [[f32; 3]; 3] {
    const LR: f32 = 0.2126;
    const LG: f32 = 0.7152;
    const LB: f32 = 0.0722;
    let inv = 1.0 - sat;
    [
        [LR * inv + sat, LG * inv, LB * inv],
        [LR * inv, LG * inv + sat, LB * inv],
        [LR * inv, LG * inv, LB * inv + sat],
    ]
}

fn mat3_mul(a: [[f32; 3]; 3], b: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let mut out = [[0.0f32; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
    }
    out
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use openh264::decoder::Decoder;
    use openh264::formats::YUVSource;
    use std::fs::File;
    use std::io::{self, Read, Seek, SeekFrom};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Condvar, Mutex};
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    struct SharedFrame {
        width: u32,
        height: u32,
        rgb: Vec<u8>,
        seq: u64,
    }

    struct Control {
        paused: AtomicBool,
        stop: AtomicBool,
        wake_mu: Mutex<()>,
        wake_cv: Condvar,
    }

    /// Background-decoding animated backdrop player.
    pub struct BackdropPlayer {
        source: BackdropSource,
        control: Arc<Control>,
        latest: Arc<Mutex<Option<SharedFrame>>>,
        worker: Option<JoinHandle<()>>,
        last_seq: u64,
        last_frame: Option<(u32, u32, Vec<u8>)>,
        last_tint: Option<BackdropTint>,
    }

    impl BackdropPlayer {
        /// Spawn a player for `source`, returning `None` if the file or MP4 track cannot be opened.
        pub fn start(source: BackdropSource) -> Option<Self> {
            let (file, base_offset, mp4_size) = match open_mp4_slice(&source) {
                Ok(v) => v,
                Err(why) => {
                    log::warn!("backdrop: failed to open {source:?}: {why}");
                    return None;
                }
            };
            let track = match parse_mp4_video_track(&file, base_offset, mp4_size) {
                Ok(t) => t,
                Err(why) => {
                    log::warn!("backdrop: failed to parse MP4 track in {source:?}: {why}");
                    return None;
                }
            };
            if track.samples.is_empty() {
                log::warn!("backdrop: empty video track in {source:?}");
                return None;
            }
            let control = Arc::new(Control {
                paused: AtomicBool::new(false),
                stop: AtomicBool::new(false),
                wake_mu: Mutex::new(()),
                wake_cv: Condvar::new(),
            });
            let latest = Arc::new(Mutex::new(None));
            let worker_control = Arc::clone(&control);
            let worker_latest = Arc::clone(&latest);
            let worker = thread::Builder::new()
                .name("saito-backdrop".into())
                .spawn(move || decode_loop(file, base_offset, track, worker_control, worker_latest))
                .ok()?;
            Some(Self {
                source,
                control,
                latest,
                worker: Some(worker),
                last_seq: 0,
                last_frame: None,
                last_tint: None,
            })
        }

        pub fn source(&self) -> &BackdropSource {
            &self.source
        }

        /// Pause or resume decoding (e.g. pause during battles or when reduced motion is on).
        pub fn set_paused(&self, paused: bool) {
            let was = self.control.paused.swap(paused, Ordering::AcqRel);
            if was && !paused {
                let _g = self.control.wake_mu.lock().ok();
                self.control.wake_cv.notify_all();
            }
        }

        /// Poll for a new or re-tinted Slint [`Image`] frame.
        pub fn poll_frame(&mut self, tint: BackdropTint) -> Option<Image> {
            let mut got_new = false;
            if let Ok(mut guard) = self.latest.try_lock()
                && let Some(frame) = guard.as_ref()
                && frame.seq != self.last_seq
            {
                self.last_seq = frame.seq;
                self.last_frame = Some((frame.width, frame.height, frame.rgb.clone()));
                got_new = true;
                let _ = guard.take();
            }
            let tint_changed = self.last_tint != Some(tint);
            if !got_new && !tint_changed {
                return None;
            }
            let (w, h, rgb) = self.last_frame.as_ref()?;
            self.last_tint = Some(tint);
            let buf = tint_rgb_frame(rgb, *w, *h, tint);
            Some(Image::from_rgba8(buf))
        }
    }

    impl Drop for BackdropPlayer {
        fn drop(&mut self) {
            self.control.stop.store(true, Ordering::Release);
            {
                let _g = self.control.wake_mu.lock().ok();
                self.control.wake_cv.notify_all();
            }
            if let Some(handle) = self.worker.take() {
                let _ = handle.join();
            }
        }
    }

    fn open_mp4_slice(source: &BackdropSource) -> io::Result<(File, u64, u64)> {
        match source {
            BackdropSource::VDat(path) => {
                let mut file = File::open(path)?;
                let Some((offset, size)) = saito_extract::backdrop::find_backdrop_in_reader(&mut file)? else {
                    return Err(io::Error::new(io::ErrorKind::NotFound, "backdrop entry missing"));
                };
                Ok((file, offset, size))
            }
            BackdropSource::Mp4(path) => {
                let file = File::open(path)?;
                let size = file.metadata()?.len();
                Ok((file, 0, size))
            }
        }
    }

    struct Mp4VideoTrack {
        nal_len_size: usize,
        sps_pps_annex_b: Vec<u8>,
        samples: Vec<(u64, u32)>,
        frame_duration: Duration,
    }

    fn decode_loop(
        mut file: File,
        base_offset: u64,
        track: Mp4VideoTrack,
        control: Arc<Control>,
        latest: Arc<Mutex<Option<SharedFrame>>>,
    ) {
        let Ok(mut decoder) = Decoder::new() else {
            log::warn!("backdrop: failed to initialize OpenH264 decoder");
            return;
        };
        let mut raw_buf = Vec::<u8>::with_capacity(64 * 1024);
        let mut annex_b = Vec::<u8>::with_capacity(64 * 1024);
        let mut seq = 0u64;
        let mut idx = 0usize;
        let mut next_tick = Instant::now();

        let _ = decoder.decode(&track.sps_pps_annex_b);

        while !control.stop.load(Ordering::Acquire) {
            if control.paused.load(Ordering::Acquire) {
                if let Ok(guard) = control.wake_mu.lock() {
                    let _ = control.wake_cv.wait_timeout(guard, Duration::from_millis(250));
                }
                next_tick = Instant::now();
                continue;
            }

            let (sample_off, sample_len) = track.samples[idx];
            if sample_len > 0 && sample_len <= 8 * 1024 * 1024 {
                raw_buf.resize(sample_len as usize, 0);
                if file.seek(SeekFrom::Start(base_offset + sample_off)).is_ok()
                    && file.read_exact(&mut raw_buf).is_ok()
                {
                    annex_b.clear();
                    if idx == 0 {
                        annex_b.extend_from_slice(&track.sps_pps_annex_b);
                    }
                    avcc_to_annex_b(&raw_buf, track.nal_len_size, &mut annex_b);
                    if let Ok(Some(yuv)) = decoder.decode(&annex_b) {
                        let (w, h, rgb) = downsample_yuv420_to_rgb(&yuv);
                        if w > 0 && h > 0 {
                            seq = seq.wrapping_add(1);
                            if let Ok(mut guard) = latest.lock() {
                                *guard = Some(SharedFrame { width: w, height: h, rgb, seq });
                            }
                        }
                    }
                }
            }

            idx += 1;
            if idx >= track.samples.len() {
                idx = 0;
            }

            next_tick += track.frame_duration;
            let now = Instant::now();
            if next_tick > now {
                let wait = next_tick - now;
                if let Ok(guard) = control.wake_mu.lock() {
                    let _ = control.wake_cv.wait_timeout(guard, wait);
                }
            } else if now.saturating_duration_since(next_tick) > Duration::from_millis(200) {
                next_tick = now;
            }
        }
    }

    fn avcc_to_annex_b(sample: &[u8], nal_len_size: usize, out: &mut Vec<u8>) {
        let mut pos = 0usize;
        while pos + nal_len_size <= sample.len() {
            let mut len = 0usize;
            for b in &sample[pos..pos + nal_len_size] {
                len = (len << 8) | (*b as usize);
            }
            pos += nal_len_size;
            if len == 0 || pos + len > sample.len() {
                break;
            }
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(&sample[pos..pos + len]);
            pos += len;
        }
    }

    /// Downsample YUV420p by a factor of 4 (1920×1080 → 480×270) directly into RGB8.
    fn downsample_yuv420_to_rgb(yuv: &impl YUVSource) -> (u32, u32, Vec<u8>) {
        let (src_w, src_h) = yuv.dimensions();
        if src_w < 4 || src_h < 4 {
            return (0, 0, Vec::new());
        }
        let step = if src_w >= 1280 { 4 } else if src_w >= 640 { 2 } else { 1 };
        let dst_w = src_w / step;
        let dst_h = src_h / step;
        let (y_stride, u_stride, v_stride) = yuv.strides();
        let y_plane = yuv.y();
        let u_plane = yuv.u();
        let v_plane = yuv.v();

        let mut rgb = Vec::with_capacity(dst_w * dst_h * 3);
        for dy in 0..dst_h {
            let sy = dy * step;
            let cy = sy / 2;
            let y_row = sy * y_stride;
            let u_row = cy * u_stride;
            let v_row = cy * v_stride;
            for dx in 0..dst_w {
                let sx = dx * step;
                let cx = sx / 2;
                let y = y_plane.get(y_row + sx).copied().unwrap_or(16) as i32;
                let u = u_plane.get(u_row + cx).copied().unwrap_or(128) as i32;
                let v = v_plane.get(v_row + cx).copied().unwrap_or(128) as i32;
                // BT.601 / BT.709 fast integer conversion.
                let c = (y - 16).max(0);
                let d = u - 128;
                let e = v - 128;
                let r = ((298 * c + 409 * e + 128) >> 8).clamp(0, 255) as u8;
                let g = ((298 * c - 100 * d - 208 * e + 128) >> 8).clamp(0, 255) as u8;
                let b = ((298 * c + 516 * d + 128) >> 8).clamp(0, 255) as u8;
                rgb.push(r);
                rgb.push(g);
                rgb.push(b);
            }
        }
        (dst_w as u32, dst_h as u32, rgb)
    }

    // ---- Minimal ISO-BMFF (MP4) moov parser ---------------------------------------------------------------

    fn parse_mp4_video_track(file: &File, base_offset: u64, mp4_size: u64) -> io::Result<Mp4VideoTrack> {
        let mut f = file.try_clone()?;
        let moov = find_top_box(&mut f, base_offset, mp4_size, *b"moov")?
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "MP4 missing moov box"))?;
        for (kind, payload) in iter_boxes(&moov) {
            if kind == *b"trak"
                && let Some(track) = parse_trak(payload)
            {
                return Ok(track);
            }
        }
        Err(io::Error::new(io::ErrorKind::InvalidData, "MP4 has no AVC video track"))
    }

    fn find_top_box(file: &mut File, base: u64, total: u64, target: [u8; 4]) -> io::Result<Option<Vec<u8>>> {
        let mut pos = 0u64;
        let mut hdr = [0u8; 8];
        while pos + 8 <= total {
            file.seek(SeekFrom::Start(base + pos))?;
            file.read_exact(&mut hdr)?;
            let mut size = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as u64;
            let kind = [hdr[4], hdr[5], hdr[6], hdr[7]];
            let mut header_len = 8u64;
            if size == 1 {
                let mut ext = [0u8; 8];
                file.read_exact(&mut ext)?;
                size = u64::from_be_bytes(ext);
                header_len = 16;
            } else if size == 0 {
                size = total - pos;
            }
            if size < header_len || pos + size > total {
                break;
            }
            if kind == target {
                let payload_len = (size - header_len) as usize;
                if payload_len > 16 * 1024 * 1024 {
                    return Ok(None);
                }
                let mut buf = vec![0u8; payload_len];
                file.read_exact(&mut buf)?;
                return Ok(Some(buf));
            }
            pos += size;
        }
        Ok(None)
    }

    fn iter_boxes(mut data: &[u8]) -> Vec<([u8; 4], &[u8])> {
        let mut out = Vec::new();
        while data.len() >= 8 {
            let size32 = u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as usize;
            let kind = [data[4], data[5], data[6], data[7]];
            let (size, hdr) = if size32 == 1 {
                if data.len() < 16 {
                    break;
                }
                let s = u64::from_be_bytes(data[8..16].try_into().unwrap()) as usize;
                (s, 16)
            } else if size32 == 0 {
                (data.len(), 8)
            } else {
                (size32, 8)
            };
            if size < hdr || size > data.len() {
                break;
            }
            out.push((kind, &data[hdr..size]));
            data = &data[size..];
        }
        out
    }

    fn parse_trak(trak: &[u8]) -> Option<Mp4VideoTrack> {
        let mdia = iter_boxes(trak).into_iter().find(|(k, _)| *k == *b"mdia")?.1;
        let mut timescale = 30_000u32;
        let mut minf = None;
        for (k, p) in iter_boxes(mdia) {
            if k == *b"mdhd" {
                timescale = parse_mdhd_timescale(p).unwrap_or(timescale);
            } else if k == *b"minf" {
                minf = Some(p);
            }
        }
        let stbl = iter_boxes(minf?).into_iter().find(|(k, _)| *k == *b"stbl")?.1;
        let mut avcc = None;
        let mut sample_sizes = Vec::new();
        let mut stsc_entries = Vec::new();
        let mut chunk_offsets = Vec::new();
        let mut first_delta = 1001u32;

        for (k, p) in iter_boxes(stbl) {
            match &k {
                b"stsd" => avcc = parse_stsd_avcc(p),
                b"stsz" => sample_sizes = parse_stsz(p),
                b"stsc" => stsc_entries = parse_stsc(p),
                b"stco" => chunk_offsets = parse_stco(p),
                b"co64" => chunk_offsets = parse_co64(p),
                b"stts" => {
                    if let Some(d) = parse_stts_first_delta(p) {
                        first_delta = d;
                    }
                }
                _ => {}
            }
        }
        let (nal_len_size, sps_pps_annex_b) = avcc?;
        let samples = build_sample_table(&sample_sizes, &stsc_entries, &chunk_offsets);
        if samples.is_empty() {
            return None;
        }
        let secs = if timescale > 0 && first_delta > 0 {
            (first_delta as f64 / timescale as f64).clamp(1.0 / 120.0, 0.25)
        } else {
            1001.0 / 30_000.0
        };
        Some(Mp4VideoTrack {
            nal_len_size,
            sps_pps_annex_b,
            samples,
            frame_duration: Duration::from_secs_f64(secs),
        })
    }

    fn parse_mdhd_timescale(p: &[u8]) -> Option<u32> {
        let ver = *p.first()?;
        let off = if ver == 1 { 20 } else { 12 };
        let bytes: [u8; 4] = p.get(off..off + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(bytes))
    }

    fn parse_stsd_avcc(p: &[u8]) -> Option<(usize, Vec<u8>)> {
        // FullBox (4B) + entry_count (4B) + visual sample entries.
        let entries = p.get(8..)?;
        for (kind, payload) in iter_boxes(entries) {
            if kind == *b"avc1" || kind == *b"avc3" {
                // VisualSampleEntry has 78 bytes of fixed header before child boxes.
                let children = payload.get(78..)?;
                for (ck, cp) in iter_boxes(children) {
                    if ck == *b"avcC" {
                        return parse_avcc(cp);
                    }
                }
            }
        }
        None
    }

    fn parse_avcc(p: &[u8]) -> Option<(usize, Vec<u8>)> {
        if p.len() < 7 {
            return None;
        }
        let nal_len_size = ((p[4] & 0x03) as usize) + 1;
        let num_sps = (p[5] & 0x1F) as usize;
        let mut pos = 6usize;
        let mut out = Vec::new();
        for _ in 0..num_sps {
            let len = u16::from_be_bytes(p.get(pos..pos + 2)?.try_into().ok()?) as usize;
            pos += 2;
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(p.get(pos..pos + len)?);
            pos += len;
        }
        let num_pps = *p.get(pos)? as usize;
        pos += 1;
        for _ in 0..num_pps {
            let len = u16::from_be_bytes(p.get(pos..pos + 2)?.try_into().ok()?) as usize;
            pos += 2;
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(p.get(pos..pos + len)?);
            pos += len;
        }
        (!out.is_empty()).then_some((nal_len_size, out))
    }

    fn parse_stsz(p: &[u8]) -> Vec<u32> {
        if p.len() < 12 {
            return Vec::new();
        }
        let default_size = u32::from_be_bytes(p[4..8].try_into().unwrap());
        let count = u32::from_be_bytes(p[8..12].try_into().unwrap()) as usize;
        if default_size != 0 {
            return vec![default_size; count.min(100_000)];
        }
        let mut out = Vec::with_capacity(count.min((p.len() - 12) / 4));
        for chunk in p[12..].chunks_exact(4).take(count) {
            out.push(u32::from_be_bytes(chunk.try_into().unwrap()));
        }
        out
    }

    fn parse_stsc(p: &[u8]) -> Vec<(u32, u32)> {
        if p.len() < 8 {
            return Vec::new();
        }
        let count = u32::from_be_bytes(p[4..8].try_into().unwrap()) as usize;
        let mut out = Vec::with_capacity(count.min((p.len() - 8) / 12));
        for chunk in p[8..].chunks_exact(12).take(count) {
            let first_chunk = u32::from_be_bytes(chunk[0..4].try_into().unwrap());
            let samples_per_chunk = u32::from_be_bytes(chunk[4..8].try_into().unwrap());
            out.push((first_chunk, samples_per_chunk));
        }
        out
    }

    fn parse_stco(p: &[u8]) -> Vec<u64> {
        if p.len() < 8 {
            return Vec::new();
        }
        let count = u32::from_be_bytes(p[4..8].try_into().unwrap()) as usize;
        p[8..]
            .chunks_exact(4)
            .take(count)
            .map(|c| u32::from_be_bytes(c.try_into().unwrap()) as u64)
            .collect()
    }

    fn parse_co64(p: &[u8]) -> Vec<u64> {
        if p.len() < 8 {
            return Vec::new();
        }
        let count = u32::from_be_bytes(p[4..8].try_into().unwrap()) as usize;
        p[8..]
            .chunks_exact(8)
            .take(count)
            .map(|c| u64::from_be_bytes(c.try_into().unwrap()))
            .collect()
    }

    fn parse_stts_first_delta(p: &[u8]) -> Option<u32> {
        if p.len() < 16 {
            return None;
        }
        let count = u32::from_be_bytes(p[4..8].try_into().ok()?);
        if count == 0 {
            return None;
        }
        Some(u32::from_be_bytes(p[12..16].try_into().ok()?))
    }

    fn build_sample_table(sizes: &[u32], stsc: &[(u32, u32)], chunk_offsets: &[u64]) -> Vec<(u64, u32)> {
        let mut out = Vec::with_capacity(sizes.len());
        let mut sample_idx = 0usize;
        for (chunk_i, &chunk_off) in chunk_offsets.iter().enumerate() {
            let chunk_num = (chunk_i as u32) + 1;
            let spc = stsc
                .iter()
                .rev()
                .find(|(first, _)| *first <= chunk_num)
                .map_or(0, |(_, s)| *s) as usize;
            let mut off = chunk_off;
            for _ in 0..spc {
                let Some(&sz) = sizes.get(sample_idx) else {
                    return out;
                };
                out.push((off, sz));
                off = off.saturating_add(sz as u64);
                sample_idx += 1;
            }
        }
        out
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm_stub {
    use super::*;

    pub struct BackdropPlayer {
        source: BackdropSource,
    }

    impl BackdropPlayer {
        pub fn start(_source: BackdropSource) -> Option<Self> {
            None
        }
        pub fn source(&self) -> &BackdropSource {
            &self.source
        }
        pub fn set_paused(&self, _paused: bool) {}
        pub fn poll_frame(&mut self, _tint: BackdropTint) -> Option<Image> {
            None
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::BackdropPlayer;
#[cfg(target_arch = "wasm32")]
pub use wasm_stub::BackdropPlayer;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hue_rotation_zero_is_identity() {
        let m = hue_rotation_matrix(0.0);
        for r in 0..3 {
            for c in 0..3 {
                let expected = if r == c { 1.0 } else { 0.0 };
                assert!((m[r][c] - expected).abs() < 1e-4, "m[{r}][{c}] = {}", m[r][c]);
            }
        }
    }

    #[test]
    fn tint_matrix_desaturates_silver() {
        let silver = BackdropTint { hue_deg: 210, sat_pct: 5, ground: [24, 28, 36] };
        let mat = TintMatrix::from_tint(silver);
        let px = mat.apply(0, 220, 255);
        // Strong cyan should become nearly neutral grey-silver.
        let spread = px.r.max(px.g).max(px.b) - px.r.min(px.g).min(px.b);
        assert!(spread <= 28, "expected low chroma for silver tint, got {px:?}");
    }

    #[test]
    fn tint_matrix_shifts_cyan_toward_red() {
        let red = BackdropTint { hue_deg: 350, sat_pct: 80, ground: [72, 14, 26] };
        let mat = TintMatrix::from_tint(red);
        let px = mat.apply(40, 220, 240);
        assert!(px.r > px.g && px.r > px.b, "expected warm red-shifted pixel, got {px:?}");
    }
}
