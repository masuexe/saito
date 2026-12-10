//! Extraction of the Legacy Collection animated menu backdrop video (`0x49849547`) from
//! `launcher/data/v1.dat` or `launcher/data/v2.dat`.
//!
//! Both Vol. 1's `v1.dat` and Vol. 2's `v2.dat` share the same CRC32-indexed container format as
//! `vol1.dat` / `vol2.dat`: a little-endian `u32` entry count followed by `count` 12-byte records
//! `(crc32_hash: u32, offset: u32, size: u32)`. Entry `0x49849547` is identical across both volumes
//! (1920×1080 29.97fps H.264 Main / no-B-frames MP4, 24s seamless loop).

use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Legacy Collection Vol. 1 launcher video archive filename.
pub const V1_FILE: &str = "v1.dat";
/// Legacy Collection Vol. 2 launcher video archive filename.
pub const V2_FILE: &str = "v2.dat";
/// Compacted copy filename when stowed beside ROM copies.
pub const BACKDROP_COPY_FILE: &str = "backdrop.mp4";
/// CRC32 entry hash of the shared looping menu backdrop video inside `v1.dat` / `v2.dat`.
pub const BACKDROP_HASH: u32 = 0x4984_9547;

/// Upper bound on archive entry count to guard against corrupt headers.
const MAX_ENTRIES: usize = 4096;
/// Upper bound on extracted MP4 size (64 MiB).
const MAX_VIDEO_BYTES: u64 = 64 * 1024 * 1024;

/// Where the Legacy Collection animated backdrop MP4 can be read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackdropSource {
    /// Inside `launcher/data/v1.dat` or `v2.dat` at [`BACKDROP_HASH`].
    VDat(PathBuf),
    /// A standalone extracted `backdrop.mp4` file.
    Mp4(PathBuf),
}

/// Locate the byte range `(offset, size)` of [`BACKDROP_HASH`] inside `v1.dat` / `v2.dat`,
/// verifying that the payload starts with an MP4 `ftyp` box.
pub fn find_backdrop_in_reader<R: Read + Seek>(reader: &mut R) -> io::Result<Option<(u64, u64)>> {
    reader.seek(SeekFrom::Start(0))?;
    let mut count_buf = [0u8; 4];
    if let Err(e) = reader.read_exact(&mut count_buf) {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            return Ok(None);
        }
        return Err(e);
    }
    let count = u32::from_le_bytes(count_buf) as usize;
    if count == 0 || count > MAX_ENTRIES {
        return Ok(None);
    }
    let mut table = vec![0u8; count * 12];
    reader.read_exact(&mut table)?;

    for rec in table.chunks_exact(12) {
        let hash = u32::from_le_bytes([rec[0], rec[1], rec[2], rec[3]]);
        let offset = u32::from_le_bytes([rec[4], rec[5], rec[6], rec[7]]) as u64;
        let size = u32::from_le_bytes([rec[8], rec[9], rec[10], rec[11]]) as u64;
        if hash == BACKDROP_HASH {
            if size < 16 || size > MAX_VIDEO_BYTES {
                return Ok(None);
            }
            reader.seek(SeekFrom::Start(offset))?;
            let mut head = [0u8; 12];
            reader.read_exact(&mut head)?;
            if &head[4..8] != b"ftyp" {
                return Ok(None);
            }
            return Ok(Some((offset, size)));
        }
    }
    Ok(None)
}

/// Locate the byte range `(offset, size)` of the animated backdrop MP4 in `v_dat_path`.
pub fn find_backdrop_in_v_dat(v_dat_path: &Path) -> io::Result<Option<(u64, u64)>> {
    let mut file = saito_files::File::open(v_dat_path)?;
    find_backdrop_in_reader(&mut file)
}

/// Read the complete animated backdrop MP4 bytes from a [`BackdropSource`].
pub fn read_backdrop_mp4(source: &BackdropSource) -> io::Result<Vec<u8>> {
    match source {
        BackdropSource::VDat(path) => {
            let mut file = saito_files::File::open(path)?;
            let Some((offset, size)) = find_backdrop_in_reader(&mut file)? else {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("backdrop video {BACKDROP_HASH:#010x} not found in {}", path.display()),
                ));
            };
            file.seek(SeekFrom::Start(offset))?;
            let mut out = vec![0u8; size as usize];
            file.read_exact(&mut out)?;
            Ok(out)
        }
        BackdropSource::Mp4(path) => {
            let mut file = saito_files::File::open(path)?;
            let mut out = Vec::new();
            file.read_to_end(&mut out)?;
            if out.len() < 16 || &out[4..8] != b"ftyp" {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "not a valid MP4 backdrop"));
            }
            Ok(out)
        }
    }
}

/// Validate a transferred/stowed `backdrop.mp4` copy (`name == BACKDROP_COPY_FILE`, valid MP4 `ftyp` header,
/// and within [`MAX_VIDEO_BYTES`]).
pub fn is_valid_backdrop_copy(name: &str, bytes: &[u8]) -> bool {
    name == BACKDROP_COPY_FILE
        && bytes.len() >= 16
        && (bytes.len() as u64) <= MAX_VIDEO_BYTES
        && &bytes[4..8] == b"ftyp"
}

/// Extract the animated backdrop MP4 from `source` and stow it as `backdrop.mp4` inside `dir`.
pub fn stow_backdrop(source: &BackdropSource, dir: &Path) -> io::Result<PathBuf> {
    let mp4 = read_backdrop_mp4(source)?;
    let dst = dir.join(BACKDROP_COPY_FILE);
    saito_files::stow(&dst, mp4)?;
    Ok(dst)
}

/// Case-insensitively find a file named `target` directly inside `dir`.
fn find_file_in_dir(dir: &Path, target: &str) -> Option<PathBuf> {
    let exact = dir.join(target);
    if saito_files::is_file(&exact) {
        return Some(exact);
    }
    let read = saito_files::read_dir(dir).ok()?;
    for entry in read.flatten() {
        let path = entry.path();
        if path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case(target)) && saito_files::is_file(&path) {
            return Some(path);
        }
    }
    None
}

/// Search `folder` (its common Legacy Collection paths and immediate subfolders, matching filenames
/// case-insensitively) for a valid `v1.dat`, `v2.dat`, or `backdrop.mp4`.
pub fn find_backdrop_in_folder(folder: &Path) -> Option<BackdropSource> {
    let mut dirs = vec![
        folder.join("launcher").join("data"),
        folder.join("exe").join("data"),
        folder.join("exe"),
        folder.join("data"),
        folder.to_path_buf(),
    ];
    if let Ok(read) = saito_files::read_dir(folder) {
        let mut subdirs: Vec<PathBuf> = read.flatten().map(|e| e.path()).filter(|p| saito_files::is_dir(p)).collect();
        subdirs.sort();
        for sub in subdirs {
            dirs.push(sub.join("launcher").join("data"));
            dirs.push(sub.join("exe").join("data"));
            dirs.push(sub.join("exe"));
            dirs.push(sub.join("data"));
            dirs.push(sub);
        }
    }
    for dir in &dirs {
        for name in [V1_FILE, V2_FILE] {
            if let Some(path) = find_file_in_dir(dir, name)
                && find_backdrop_in_v_dat(&path).ok().flatten().is_some()
            {
                return Some(BackdropSource::VDat(path));
            }
        }
    }
    for dir in &dirs {
        if let Some(path) = find_file_in_dir(dir, BACKDROP_COPY_FILE) {
            let source = BackdropSource::Mp4(path);
            if read_backdrop_mp4(&source).is_ok() {
                return Some(source);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn fake_v_dat(entries: &[(u32, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        let header_len = 4 + entries.len() * 12;
        let mut offset = header_len;
        for (hash, data) in entries {
            out.extend_from_slice(&hash.to_le_bytes());
            out.extend_from_slice(&(offset as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            offset += data.len();
        }
        for (_, data) in entries {
            out.extend_from_slice(data);
        }
        out
    }

    #[test]
    fn finds_valid_mp4_backdrop_entry() {
        let mp4 = b"\x00\x00\x00\x18ftypmp42\x00\x00\x00\x00mp42isom";
        let other = b"not a video at all";
        let raw = fake_v_dat(&[(0x1234_5678, other), (BACKDROP_HASH, mp4)]);
        let mut cursor = Cursor::new(raw);
        let found = find_backdrop_in_reader(&mut cursor).unwrap();
        assert_eq!(found, Some(((4 + 24 + other.len()) as u64, mp4.len() as u64)));
    }

    #[test]
    fn rejects_non_mp4_payload_for_backdrop_hash() {
        let bogus = b"0123456789abcdef0123456789abcdef";
        let raw = fake_v_dat(&[(BACKDROP_HASH, bogus)]);
        let mut cursor = Cursor::new(raw);
        assert_eq!(find_backdrop_in_reader(&mut cursor).unwrap(), None);
    }

    #[test]
    fn returns_none_when_hash_missing() {
        let raw = fake_v_dat(&[(0xdead_beef, b"\x00\x00\x00\x18ftypmp42\x00\x00\x00\x00")]);
        let mut cursor = Cursor::new(raw);
        assert_eq!(find_backdrop_in_reader(&mut cursor).unwrap(), None);
    }

    #[test]
    fn finds_and_stows_backdrop_from_folder_case_insensitively() {
        let dir = tempfile::tempdir().unwrap();
        let mp4 = b"\x00\x00\x00\x18ftypmp42\x00\x00\x00\x00mp42isom";
        let vdat = fake_v_dat(&[(BACKDROP_HASH, mp4)]);
        let path = dir.path().join("Vol2").join("V2.DAT");
        saito_files::create_dir_all(path.parent().unwrap()).unwrap();
        saito_files::write(&path, &vdat).unwrap();

        let found = find_backdrop_in_folder(dir.path()).expect("should find V2.DAT inside subfolder");
        assert_eq!(found, BackdropSource::VDat(path));

        let dst_dir = tempfile::tempdir().unwrap();
        let stowed = stow_backdrop(&found, dst_dir.path()).unwrap();
        assert_eq!(stowed, dst_dir.path().join(BACKDROP_COPY_FILE));
        let bytes = saito_files::read(&stowed).unwrap();
        assert_eq!(bytes, mp4);
        assert!(is_valid_backdrop_copy(BACKDROP_COPY_FILE, &bytes));
        assert!(!is_valid_backdrop_copy("other.mp4", &bytes));
        assert!(!is_valid_backdrop_copy(BACKDROP_COPY_FILE, b"not an mp4 at all!!"));
    }
}
