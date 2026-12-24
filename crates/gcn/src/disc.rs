//! Random-access GameCube disc reader supporting `.rvz` (Zstandard + RVZPack),
//! raw `.iso` / `.gcm`, and Stored `.zip` containers.
//!
//! Reads only the chunks required by `boot.bin`, the FST, `main.dol` (for the
//! BGM table), and each requested audio track on demand.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::io::{self, Read, Seek, SeekFrom};

use crate::{SONG_ENDING, SONG_OPENING, SONG_OPENING_VOCAL};

const RVZ_MAGIC: &[u8; 4] = b"RVZ\x01";
const GC_DISC_MAGIC: u32 = 0xC233_9F3D;
const RVZ_COMP_NONE: u32 = 0;
const RVZ_COMP_ZSTD: u32 = 5;
const RVZ_CACHE_CHUNKS: usize = 8;
const MAX_CHUNK_SIZE: usize = 2 * 1024 * 1024;
const MAX_GROUPS: usize = 200_000;
const MAX_FST_SIZE: usize = 8 * 1024 * 1024;
const MAX_DOL_SIZE: usize = 16 * 1024 * 1024;
/// Maximum allowed GameCube disc image size when unpacking a compressed ZIP member (~1.5 GiB).
const MAX_DISC_IMAGE_BYTES: u64 = 1_600_000_000;
/// Maximum allowed single-channel `.dsp` payload allocation (32 MiB; largest Transmission mono DSP is ~3.5 MiB).
const MAX_TRACK_CHANNEL_BYTES: usize = 32 * 1024 * 1024;

/// Trait alias for random-access byte sources (`saito_files::File`, `std::fs::File`, `io::Cursor`, etc.).
pub trait ReadSeek: Read + Seek + Send {}
impl<T: Read + Seek + Send> ReadSeek for T {}

/// Error returned while opening or reading a GameCube disc image or audio pack.
#[derive(Debug)]
pub enum OpenError {
    Io(io::Error),
    InvalidFormat(String),
    UnsupportedGame([u8; 6]),
    UnsupportedCompression(String),
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::InvalidFormat(msg) => write!(f, "{msg}"),
            Self::UnsupportedGame(id) => {
                let s = String::from_utf8_lossy(id);
                write!(f, "expected Rockman EXE Transmission / Mega Man Network Transmission (GREJ08/GREE08/GREP08), got {s}")
            }
            Self::UnsupportedCompression(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for OpenError {}

impl From<io::Error> for OpenError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

/// Zero-copy sub-range reader used for Stored entries inside a `.zip` archive.
pub struct SliceReader {
    inner: Box<dyn ReadSeek>,
    base: u64,
    len: u64,
    pos: u64,
}

impl SliceReader {
    pub fn new(inner: Box<dyn ReadSeek>, base: u64, len: u64) -> Self {
        Self { inner, base, len, pos: 0 }
    }
}

impl Read for SliceReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.len {
            return Ok(0);
        }
        let max = (self.len - self.pos).min(buf.len() as u64) as usize;
        self.inner.seek(SeekFrom::Start(self.base + self.pos))?;
        let n = self.inner.read(&mut buf[..max])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for SliceReader {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let next = match pos {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(d) => self.len.checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        };
        let next = next.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek before slice start"))?;
        self.pos = next;
        Ok(self.pos)
    }
}

#[derive(Clone, Copy)]
struct RvzGroup {
    data_offset: u32,
    data_size: u32,
    rvz_packed_size: u32,
}

struct RvzDisc {
    reader: Box<dyn ReadSeek>,
    compression: u32,
    chunk_size: usize,
    iso_size: u64,
    groups: Vec<RvzGroup>,
    cache: VecDeque<(usize, Vec<u8>)>,
}

impl RvzDisc {
    fn open(mut reader: Box<dyn ReadSeek>) -> Result<Self, OpenError> {
        reader.seek(SeekFrom::Start(0))?;
        let mut hdr = [0u8; 0x48];
        reader.read_exact(&mut hdr)?;
        if &hdr[0..4] != RVZ_MAGIC {
            return Err(OpenError::InvalidFormat("not an RVZ file".into()));
        }
        let disc_struct_size = u32::from_be_bytes(hdr[0x0C..0x10].try_into().unwrap()) as usize;
        let iso_size = u64::from_be_bytes(hdr[0x24..0x2C].try_into().unwrap());
        if !(0xD4..=4096).contains(&disc_struct_size) {
            return Err(OpenError::InvalidFormat(format!("invalid RVZ disc struct size {disc_struct_size}")));
        }
        let mut dhead = vec![0u8; disc_struct_size];
        reader.read_exact(&mut dhead)?;
        let disc_type = u32::from_be_bytes(dhead[0x00..0x04].try_into().unwrap());
        let compression = u32::from_be_bytes(dhead[0x04..0x08].try_into().unwrap());
        let chunk_size = u32::from_be_bytes(dhead[0x0C..0x10].try_into().unwrap()) as usize;
        if disc_type != 1 {
            return Err(OpenError::InvalidFormat(format!("expected GameCube disc (type 1), got type {disc_type}")));
        }
        if compression != RVZ_COMP_NONE && compression != RVZ_COMP_ZSTD {
            return Err(OpenError::UnsupportedCompression(format!(
                "unsupported RVZ compression method {compression} (expected None or Zstandard)"
            )));
        }
        if chunk_size < 0x8000 || chunk_size > MAX_CHUNK_SIZE || !chunk_size.is_power_of_two() {
            return Err(OpenError::InvalidFormat(format!("invalid RVZ chunk size {chunk_size}")));
        }
        let n_groups = u32::from_be_bytes(dhead[0xC4..0xC8].try_into().unwrap()) as usize;
        let group_off = u64::from_be_bytes(dhead[0xC8..0xD0].try_into().unwrap());
        let group_size = u32::from_be_bytes(dhead[0xD0..0xD4].try_into().unwrap()) as usize;
        if n_groups == 0 || n_groups > MAX_GROUPS || group_size > MAX_GROUPS * 12 + 4096 {
            return Err(OpenError::InvalidFormat(format!("invalid RVZ group table ({n_groups} groups)")));
        }

        reader.seek(SeekFrom::Start(group_off))?;
        let mut gdata = vec![0u8; group_size];
        reader.read_exact(&mut gdata)?;
        let expected_gbytes = n_groups * 12;
        if gdata.len() != expected_gbytes {
            gdata = zstd_decompress(&gdata, expected_gbytes)?;
        }
        if gdata.len() < expected_gbytes {
            return Err(OpenError::InvalidFormat("RVZ group table truncated".into()));
        }
        let mut groups = Vec::with_capacity(n_groups);
        for chunk in gdata[..expected_gbytes].chunks_exact(12) {
            groups.push(RvzGroup {
                data_offset: u32::from_be_bytes(chunk[0..4].try_into().unwrap()),
                data_size: u32::from_be_bytes(chunk[4..8].try_into().unwrap()),
                rvz_packed_size: u32::from_be_bytes(chunk[8..12].try_into().unwrap()),
            });
        }
        Ok(Self {
            reader,
            compression,
            chunk_size,
            iso_size,
            groups,
            cache: VecDeque::with_capacity(RVZ_CACHE_CHUNKS),
        })
    }

    fn read_chunk(&mut self, idx: usize) -> Result<&[u8], OpenError> {
        if let Some(pos) = self.cache.iter().position(|(i, _)| *i == idx) {
            let entry = self.cache.remove(pos).unwrap();
            self.cache.push_back(entry);
            return Ok(&self.cache.back().unwrap().1);
        }
        let group = *self
            .groups
            .get(idx)
            .ok_or_else(|| OpenError::InvalidFormat(format!("RVZ chunk {idx} out of range")))?;

        let mut buf = if group.data_size == 0 {
            vec![0u8; self.chunk_size]
        } else {
            let compressed = (group.data_size & 0x8000_0000) != 0;
            let sz = (group.data_size & 0x7FFF_FFFF) as usize;
            if sz > self.chunk_size + 65_536 {
                return Err(OpenError::InvalidFormat(format!("RVZ chunk {idx} size {sz} out of range")));
            }
            let file_off = u64::from(group.data_offset) << 2;
            self.reader.seek(SeekFrom::Start(file_off))?;
            let mut raw = vec![0u8; sz];
            self.reader.read_exact(&mut raw)?;

            if compressed {
                if self.compression != RVZ_COMP_ZSTD {
                    return Err(OpenError::UnsupportedCompression("compressed chunk in uncompressed RVZ".into()));
                }
                let out_cap = if group.rvz_packed_size > 0 {
                    (group.rvz_packed_size as usize).min(self.chunk_size + 65_536)
                } else {
                    self.chunk_size
                };
                raw = zstd_decompress(&raw, out_cap)?;
            }

            if group.rvz_packed_size != 0 {
                unpack_rvz_chunk(&raw, self.chunk_size)?
            } else {
                raw
            }
        };
        if buf.len() < self.chunk_size {
            buf.resize(self.chunk_size, 0);
        } else if buf.len() > self.chunk_size {
            buf.truncate(self.chunk_size);
        }
        if self.cache.len() >= RVZ_CACHE_CHUNKS {
            self.cache.pop_front();
        }
        self.cache.push_back((idx, buf));
        Ok(&self.cache.back().unwrap().1)
    }

    fn read_at(&mut self, mut off: u64, mut dst: &mut [u8]) -> Result<(), OpenError> {
        if off.checked_add(dst.len() as u64).is_none_or(|end| end > self.iso_size && self.iso_size > 0) {
            return Err(OpenError::InvalidFormat("RVZ read past end of disc".into()));
        }
        while !dst.is_empty() {
            let cidx = (off / self.chunk_size as u64) as usize;
            let coff = (off % self.chunk_size as u64) as usize;
            let take = dst.len().min(self.chunk_size - coff);
            let chunk = self.read_chunk(cidx)?;
            dst[..take].copy_from_slice(&chunk[coff..coff + take]);
            off += take as u64;
            dst = &mut dst[take..];
        }
        Ok(())
    }
}

fn zstd_decompress(src: &[u8], max_out: usize) -> Result<Vec<u8>, OpenError> {
    let mut decoder = ruzstd::decoding::StreamingDecoder::new(src)
        .map_err(|e| OpenError::InvalidFormat(format!("zstd header error: {e}")))?;
    let mut out = Vec::with_capacity(max_out);
    let mut limited = (&mut decoder).take((max_out as u64).saturating_add(1));
    limited.read_to_end(&mut out)?;
    if out.len() > max_out {
        return Err(OpenError::InvalidFormat("zstd output exceeded expected chunk size".into()));
    }
    Ok(out)
}

/// Unpack an RVZPack-encoded chunk. LFG junk blocks (bit 31 set, 68-byte seed)
/// are emitted as zero runs since non-junk FST files never use junk blocks.
fn unpack_rvz_chunk(raw: &[u8], chunk_size: usize) -> Result<Vec<u8>, OpenError> {
    let mut out = Vec::with_capacity(chunk_size);
    let mut pos = 0usize;
    while pos < raw.len() {
        if pos + 4 > raw.len() {
            return Err(OpenError::InvalidFormat("truncated RVZPack block header".into()));
        }
        let val = u32::from_be_bytes(raw[pos..pos + 4].try_into().unwrap());
        pos += 4;
        if (val & 0x8000_0000) != 0 {
            let n = (val & 0x7FFF_FFFF) as usize;
            if pos + 68 > raw.len() || out.len().saturating_add(n) > chunk_size {
                return Err(OpenError::InvalidFormat("invalid RVZPack junk run".into()));
            }
            pos += 68;
            out.resize(out.len() + n, 0);
        } else {
            let n = val as usize;
            if pos + n > raw.len() || out.len().saturating_add(n) > chunk_size {
                return Err(OpenError::InvalidFormat("invalid RVZPack literal run".into()));
            }
            out.extend_from_slice(&raw[pos..pos + n]);
            pos += n;
        }
    }
    Ok(out)
}

enum DiscBackend {
    RawIso { reader: Box<dyn ReadSeek>, size: u64 },
    Rvz(RvzDisc),
}

impl DiscBackend {
    fn disc_size(&self) -> u64 {
        match self {
            Self::RawIso { size, .. } => *size,
            Self::Rvz(rvz) => {
                if rvz.iso_size > 0 {
                    rvz.iso_size
                } else {
                    (rvz.groups.len() as u64).saturating_mul(rvz.chunk_size as u64)
                }
            }
        }
    }

    fn read_at(&mut self, off: u64, dst: &mut [u8]) -> Result<(), OpenError> {
        match self {
            Self::RawIso { reader, size } => {
                if off.checked_add(dst.len() as u64).is_none_or(|end| end > *size) {
                    return Err(OpenError::InvalidFormat("ISO read past end of disc".into()));
                }
                reader.seek(SeekFrom::Start(off))?;
                reader.read_exact(dst)?;
                Ok(())
            }
            Self::Rvz(rvz) => rvz.read_at(off, dst),
        }
    }
}

/// Disc location for one stereo DSP BGM track (`audio/*_L.dsp` + `audio/*_R.dsp`).
#[derive(Clone, Copy, Debug)]
pub struct DiscDspEntry {
    pub song_id: u16,
    pub left_off: u64,
    pub left_size: u32,
    pub right_off: u64,
    pub right_size: u32,
    pub volume: u8,
    pub looping: bool,
    pub loop_byte_off: u32,
}

/// Disc location for one THP OP/ED movie file (`THPFiles/*.thp`).
#[derive(Clone, Copy, Debug)]
pub struct DiscThpEntry {
    pub song_id: u16,
    pub file_off: u64,
    pub file_size: u32,
    pub volume: u8,
}

/// Open GameCube disc handle with parsed FST and *Rockman EXE Transmission* BGM directory.
pub struct Disc {
    backend: DiscBackend,
    pub game_id: [u8; 6],
    pub dsp_entries: Vec<DiscDspEntry>,
    pub thp_entries: Vec<DiscThpEntry>,
}

impl Disc {
    /// Open a GameCube `.rvz` or raw `.iso`/`.gcm` image (or a Stored member inside a `.zip`).
    pub fn open(mut reader: Box<dyn ReadSeek>) -> Result<Self, OpenError> {
        reader.seek(SeekFrom::Start(0))?;
        let mut head = [0u8; 0x20];
        reader.read_exact(&mut head)?;

        // Check for a `.zip` archive containing a Stored (uncompressed) `.rvz`/`.iso`/`.gcm`.
        if &head[0..4] == b"PK\x03\x04" {
            return Self::open_zip_stored(reader);
        }

        let backend = if &head[0..4] == RVZ_MAGIC {
            DiscBackend::Rvz(RvzDisc::open(reader)?)
        } else if u32::from_be_bytes(head[0x1C..0x20].try_into().unwrap()) == GC_DISC_MAGIC {
            let size = reader.seek(SeekFrom::End(0))?;
            DiscBackend::RawIso { reader, size }
        } else {
            return Err(OpenError::InvalidFormat(
                "expected a GameCube .rvz, .iso, .gcm, or audio pack".into(),
            ));
        };

        Self::from_backend(backend)
    }

    fn open_zip_stored(mut reader: Box<dyn ReadSeek>) -> Result<Self, OpenError> {
        reader.seek(SeekFrom::Start(0))?;
        let mut archive = zip::ZipArchive::new(reader)
            .map_err(|e| OpenError::InvalidFormat(format!("invalid zip archive: {e}")))?;
        let mut found = None;
        for i in 0..archive.len() {
            let entry = archive
                .by_index(i)
                .map_err(|e| OpenError::InvalidFormat(format!("zip entry error: {e}")))?;
            if entry.is_dir() {
                continue;
            }
            let lower = entry.name().to_ascii_lowercase();
            if lower.ends_with(".rvz") || lower.ends_with(".iso") || lower.ends_with(".gcm") {
                if entry.compression() != zip::CompressionMethod::Stored {
                    return Err(OpenError::UnsupportedCompression(
                        "compressed zip entry requires audio pack extraction".into(),
                    ));
                }
                found = Some((entry.data_start(), entry.size()));
                break;
            }
        }
        let Some((base, len)) = found else {
            return Err(OpenError::InvalidFormat("no .rvz/.iso/.gcm found inside zip".into()));
        };
        let inner = archive.into_inner();
        Self::open(Box::new(SliceReader::new(inner, base, len)))
    }

    /// Stream-unpack a compressed `.rvz`/`.iso`/`.gcm` member from a `.zip` archive
    /// into `scratch`, then open it as a [`Disc`] (so callers can extract a compact
    /// `.gcnbgm` audio-only pack and immediately discard `scratch`).
    pub fn open_zip_via_scratch<S: ReadSeek + io::Write + 'static>(
        mut zip_reader: Box<dyn ReadSeek>,
        mut scratch: S,
    ) -> Result<Self, OpenError> {
        zip_reader.seek(SeekFrom::Start(0))?;
        let mut archive = zip::ZipArchive::new(zip_reader)
            .map_err(|e| OpenError::InvalidFormat(format!("invalid zip archive: {e}")))?;
        let mut target_idx = None;
        for i in 0..archive.len() {
            let entry = archive
                .by_index(i)
                .map_err(|e| OpenError::InvalidFormat(format!("zip entry error: {e}")))?;
            if entry.is_dir() {
                continue;
            }
            let lower = entry.name().to_ascii_lowercase();
            if lower.ends_with(".rvz") || lower.ends_with(".iso") || lower.ends_with(".gcm") {
                target_idx = Some(i);
                break;
            }
        }
        let Some(idx) = target_idx else {
            return Err(OpenError::InvalidFormat("no .rvz/.iso/.gcm found inside zip".into()));
        };
        {
            let mut entry = archive
                .by_index(idx)
                .map_err(|e| OpenError::InvalidFormat(format!("zip entry error: {e}")))?;
            if entry.size() > MAX_DISC_IMAGE_BYTES {
                return Err(OpenError::InvalidFormat(format!(
                    "disc image inside zip exceeds maximum GameCube disc size ({} bytes)",
                    entry.size()
                )));
            }
            let mut limited = (&mut entry).take(MAX_DISC_IMAGE_BYTES + 1);
            let copied = io::copy(&mut limited, &mut scratch)?;
            if copied > MAX_DISC_IMAGE_BYTES {
                return Err(OpenError::InvalidFormat(
                    "decompressed zip entry exceeds maximum GameCube disc size".into(),
                ));
            }
            scratch.flush()?;
        }
        scratch.seek(SeekFrom::Start(0))?;
        Self::open(Box::new(scratch))
    }

    fn from_backend(mut backend: DiscBackend) -> Result<Self, OpenError> {
        let mut boot = [0u8; 0x440];
        backend.read_at(0, &mut boot)?;
        if u32::from_be_bytes(boot[0x1C..0x20].try_into().unwrap()) != GC_DISC_MAGIC {
            return Err(OpenError::InvalidFormat("missing GameCube disc magic".into()));
        }
        let mut game_id = [0u8; 6];
        game_id.copy_from_slice(&boot[0..6]);
        if !is_transmission_game_id(&game_id) {
            return Err(OpenError::UnsupportedGame(game_id));
        }

        let dol_off = u64::from(u32::from_be_bytes(boot[0x420..0x424].try_into().unwrap()));
        let fst_off = u64::from(u32::from_be_bytes(boot[0x424..0x428].try_into().unwrap()));
        let fst_size = u32::from_be_bytes(boot[0x428..0x42C].try_into().unwrap()) as usize;
        if fst_size < 12 || fst_size > MAX_FST_SIZE {
            return Err(OpenError::InvalidFormat(format!("invalid FST size {fst_size}")));
        }
        let mut fst = vec![0u8; fst_size];
        backend.read_at(fst_off, &mut fst)?;
        let files = parse_fst(&fst)?;

        // Read main.dol header (0x100 bytes) to determine its exact byte length.
        let mut dol_hdr = [0u8; 0x100];
        backend.read_at(dol_off, &mut dol_hdr)?;
        let dol_sections = parse_dol_sections(&dol_hdr);
        let dol_len = dol_sections
            .iter()
            .filter(|s| s.size > 0)
            .map(|s| s.file_off.saturating_add(s.size))
            .max()
            .unwrap_or(0) as usize;
        if dol_len < 0x100 || dol_len > MAX_DOL_SIZE {
            return Err(OpenError::InvalidFormat(format!("invalid main.dol size {dol_len}")));
        }
        let mut dol = vec![0u8; dol_len];
        backend.read_at(dol_off, &mut dol)?;

        let disc_size = backend.disc_size();
        let dsp_entries = parse_transmission_bgm_table(&dol, &dol_sections, &files, disc_size)?;

        // Locate optional OP/ED THP movie audio files.
        let mut thp_entries = Vec::new();
        for (song_id, path, volume) in [
            (SONG_OPENING_VOCAL, "thpfiles/i20advtz.thp", 115u8),
            (SONG_OPENING, "thpfiles/i21opnng.thp", 115u8),
            (SONG_ENDING, "thpfiles/i23sroll.thp", 115u8),
        ] {
            if let Some(&(off, size)) = files.get(path) {
                thp_entries.push(DiscThpEntry {
                    song_id,
                    file_off: u64::from(off),
                    file_size: size,
                    volume,
                });
            }
        }

        Ok(Self {
            backend,
            game_id,
            dsp_entries,
            thp_entries,
        })
    }

    pub fn read_at(&mut self, off: u64, dst: &mut [u8]) -> Result<(), OpenError> {
        self.backend.read_at(off, dst)
    }

    pub fn read_vec(&mut self, off: u64, len: usize) -> Result<Vec<u8>, OpenError> {
        if len > MAX_TRACK_CHANNEL_BYTES {
            return Err(OpenError::InvalidFormat(format!(
                "track payload length {len} exceeds maximum allowed size"
            )));
        }
        let disc_size = self.backend.disc_size();
        if off.checked_add(len as u64).is_none_or(|end| end > disc_size) {
            return Err(OpenError::InvalidFormat("track payload extends past end of disc".into()));
        }
        let mut buf = vec![0u8; len];
        self.backend.read_at(off, &mut buf)?;
        Ok(buf)
    }
}

/// Check whether `game_id` is *Rockman EXE Transmission* / *Mega Man Network Transmission*
/// (`GREJ08` Japan, `GREE08` USA, `GREP08` Europe).
pub fn is_transmission_game_id(game_id: &[u8; 6]) -> bool {
    &game_id[0..3] == b"GRE" && &game_id[4..6] == b"08"
}

fn parse_fst(fst: &[u8]) -> Result<BTreeMap<String, (u32, u32)>, OpenError> {
    let root_entries = u32::from_be_bytes(fst[8..12].try_into().unwrap()) as usize;
    let str_base = root_entries
        .checked_mul(12)
        .filter(|&b| b <= fst.len())
        .ok_or_else(|| OpenError::InvalidFormat("FST entry table exceeds FST size".into()))?;
    let mut files = BTreeMap::new();
    let mut stack: Vec<(usize, String)> = vec![(root_entries, String::new())];
    for i in 1..root_entries {
        while stack.last().is_some_and(|&(end, _)| i >= end) {
            stack.pop();
        }
        let rec = &fst[i * 12..(i + 1) * 12];
        let flag_name = u32::from_be_bytes(rec[0..4].try_into().unwrap());
        let off_or_parent = u32::from_be_bytes(rec[4..8].try_into().unwrap());
        let size_or_next = u32::from_be_bytes(rec[8..12].try_into().unwrap());
        let is_dir = (flag_name >> 24) != 0;
        let name_off = str_base + (flag_name & 0x00FF_FFFF) as usize;
        if name_off >= fst.len() {
            continue;
        }
        let end = fst[name_off..]
            .iter()
            .position(|&b| b == 0)
            .map_or(fst.len(), |n| name_off + n);
        let name = String::from_utf8_lossy(&fst[name_off..end]);
        let prefix = stack.last().map_or("", |(_, p)| p.as_str());
        let full = if prefix.is_empty() {
            name.to_ascii_lowercase()
        } else {
            format!("{prefix}/{}", name.to_ascii_lowercase())
        };
        if is_dir {
            stack.push((size_or_next as usize, full));
        } else {
            files.insert(full, (off_or_parent, size_or_next));
        }
    }
    Ok(files)
}

#[derive(Clone, Copy)]
struct DolSection {
    file_off: u32,
    va: u32,
    size: u32,
}

fn parse_dol_sections(hdr: &[u8; 0x100]) -> [DolSection; 18] {
    let mut out = [DolSection { file_off: 0, va: 0, size: 0 }; 18];
    for (i, slot) in out.iter_mut().enumerate() {
        slot.file_off = u32::from_be_bytes(hdr[i * 4..i * 4 + 4].try_into().unwrap());
        slot.va = u32::from_be_bytes(hdr[0x48 + i * 4..0x48 + i * 4 + 4].try_into().unwrap());
        slot.size = u32::from_be_bytes(hdr[0x90 + i * 4..0x90 + i * 4 + 4].try_into().unwrap());
    }
    out
}

fn dol_off_to_va(sections: &[DolSection; 18], file_off: usize) -> Option<u32> {
    let fo = u32::try_from(file_off).ok()?;
    for s in sections {
        if s.size > 0 && fo >= s.file_off && fo < s.file_off.saturating_add(s.size) {
            return Some(s.va.wrapping_add(fo - s.file_off));
        }
    }
    None
}

fn dol_va_to_off(sections: &[DolSection; 18], va: u32) -> Option<usize> {
    for s in sections {
        if s.size > 0 && va >= s.va && va < s.va.saturating_add(s.size) {
            return Some((s.file_off + (va - s.va)) as usize);
        }
    }
    None
}

fn read_cstr(buf: &[u8], off: usize) -> Option<&str> {
    let tail = buf.get(off..)?;
    let end = tail.iter().position(|&b| b == 0)?;
    std::str::from_utf8(&tail[..end]).ok()
}

/// Dynamically locate and parse the 20-byte BGM descriptor table in `main.dol`
/// across all regions and revisions (JP / US / EU).
fn parse_transmission_bgm_table(
    dol: &[u8],
    sections: &[DolSection; 18],
    files: &BTreeMap<String, (u32, u32)>,
    disc_size: u64,
) -> Result<Vec<DiscDspEntry>, OpenError> {
    const ANCHOR: &[u8] = b"audio/BM20_04_L.dsp\0";
    let str_off = dol
        .windows(ANCHOR.len())
        .position(|w| w == ANCHOR)
        .ok_or_else(|| OpenError::InvalidFormat("could not locate BGM table anchor in main.dol".into()))?;
    let str_va = dol_off_to_va(sections, str_off)
        .ok_or_else(|| OpenError::InvalidFormat("BGM anchor not mapped in main.dol sections".into()))?;
    let needle = str_va.to_be_bytes();
    let ptr_off = dol
        .windows(4)
        .position(|w| w == needle)
        .filter(|&p| p >= 4)
        .ok_or_else(|| OpenError::InvalidFormat("could not locate BGM table pointer in main.dol".into()))?;
    let mut cursor = ptr_off - 4;
    let mut entries = Vec::with_capacity(30);
    while cursor + 20 <= dol.len() && entries.len() < 64 {
        let rec = &dol[cursor..cursor + 20];
        let id = u16::from_be_bytes([rec[0], rec[1]]);
        if id == 9999 {
            break;
        }
        let left_va = u32::from_be_bytes(rec[4..8].try_into().unwrap());
        let right_va = u32::from_be_bytes(rec[8..12].try_into().unwrap());
        let volume = rec[12];
        let looping = rec[13] != 0;
        let loop_byte_off = u32::from_be_bytes(rec[16..20].try_into().unwrap());
        let Some(left_str) = dol_va_to_off(sections, left_va).and_then(|o| read_cstr(dol, o)) else {
            break;
        };
        let Some(right_str) = dol_va_to_off(sections, right_va).and_then(|o| read_cstr(dol, o)) else {
            break;
        };
        let left_key = left_str.to_ascii_lowercase();
        let right_key = right_str.to_ascii_lowercase();
        let &(left_off, left_size) = files
            .get(&left_key)
            .ok_or_else(|| OpenError::InvalidFormat(format!("missing FST file {left_str}")))?;
        let &(right_off, right_size) = files
            .get(&right_key)
            .ok_or_else(|| OpenError::InvalidFormat(format!("missing FST file {right_str}")))?;
        if (left_size as usize) > MAX_TRACK_CHANNEL_BYTES
            || (right_size as usize) > MAX_TRACK_CHANNEL_BYTES
            || u64::from(left_off).checked_add(u64::from(left_size)).is_none_or(|end| end > disc_size)
            || u64::from(right_off).checked_add(u64::from(right_size)).is_none_or(|end| end > disc_size)
        {
            return Err(OpenError::InvalidFormat(format!("DSP file extent out of range for song {id}")));
        }
        entries.push(DiscDspEntry {
            song_id: id,
            left_off: u64::from(left_off),
            left_size,
            right_off: u64::from(right_off),
            right_size,
            volume,
            looping,
            loop_byte_off,
        });
        cursor += 20;
    }
    if entries.is_empty() {
        return Err(OpenError::InvalidFormat("empty BGM table in main.dol".into()));
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpacks_rvz_pack_literals_and_junk_zeros() {
        let mut raw = Vec::new();
        // Literal 4 bytes
        raw.extend_from_slice(&4u32.to_be_bytes());
        raw.extend_from_slice(b"GREJ");
        // Junk run of 6 bytes (bit 31 set + 68-byte seed)
        raw.extend_from_slice(&(0x8000_0000u32 | 6).to_be_bytes());
        raw.extend_from_slice(&[0xAAu8; 68]);
        // Literal 2 bytes
        raw.extend_from_slice(&2u32.to_be_bytes());
        raw.extend_from_slice(b"08");

        let unpacked = unpack_rvz_chunk(&raw, 16).unwrap();
        assert_eq!(unpacked, b"GREJ\0\0\0\0\0\008");
    }

    #[test]
    fn recognizes_transmission_game_ids() {
        assert!(is_transmission_game_id(b"GREJ08"));
        assert!(is_transmission_game_id(b"GREE08"));
        assert!(is_transmission_game_id(b"GREP08"));
        assert!(!is_transmission_game_id(b"GALE01"));
    }
}
