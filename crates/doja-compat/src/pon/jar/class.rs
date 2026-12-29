//! Read only Code attributes of the selected JP class. The hash is checked
//! before parsing. No class loader, reflection, file extraction or native calls.
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read};

const ROCK: &str = "19443e6f502a42773227571395c8e02f0c90f1f293ba727ce61a5f68e24f6331";

pub fn rock(jar: &[u8]) -> Option<Vec<u8>> {
    if jar.len() > 1024 * 1024 {
        return None;
    }
    let mut jar = zip::ZipArchive::new(Cursor::new(jar)).ok()?;
    let mut bytes = Vec::new();
    jar.by_name("app/Rock.class")
        .ok()?
        .take(65537)
        .read_to_end(&mut bytes)
        .ok()?;
    (format!("{:x}", Sha256::digest(&bytes)) == ROCK).then_some(bytes)
}

pub struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (data, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(data)
    }
    pub fn byte(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    pub fn short(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?))
    }
    fn block(&mut self) -> Option<&'a [u8]> {
        let n = u32::from_be_bytes(self.take(4)?.try_into().ok()?);
        self.take(n as usize)
    }
}

enum Constant<'a> {
    Other,
    Text(&'a [u8]),
    Class(u16),
    Member(u16, u16),
    NameType(u16, u16),
}

pub struct Class<'a> {
    pool: Vec<Constant<'a>>,
    methods: Vec<(&'a str, &'a str, &'a [u8])>,
}

impl<'a> Class<'a> {
    fn text(&self, i: u16) -> Option<&'a str> {
        let Constant::Text(bytes) = self.pool.get(i as usize)? else {
            return None;
        };
        std::str::from_utf8(bytes).ok()
    }
    pub fn member(&self, i: u16) -> Option<(&'a str, &'a str, &'a str)> {
        let Constant::Member(class, pair) = *self.pool.get(i as usize)? else {
            return None;
        };
        let Constant::Class(owner) = *self.pool.get(class as usize)? else {
            return None;
        };
        let Constant::NameType(name, ty) = *self.pool.get(pair as usize)? else {
            return None;
        };
        Some((self.text(owner)?, self.text(name)?, self.text(ty)?))
    }
    pub fn read(bytes: &'a [u8]) -> Option<Self> {
        use Constant::*;
        let mut r = Reader(bytes.strip_prefix(&[0xca, 0xfe, 0xba, 0xbe])?);
        r.take(4)?; // minor, major
        let mut pool = vec![Other];
        for _ in 1..r.short()? {
            pool.push(match r.byte()? {
                1 => {
                    let n = r.short()?;
                    Text(r.take(n as usize)?)
                }
                7 => Class(r.short()?),
                8 => {
                    r.short()?;
                    Other
                }
                9 | 10 => Member(r.short()?, r.short()?),
                12 => NameType(r.short()?, r.short()?),
                _ => return None,
            });
        }
        let mut class = Self {
            pool,
            methods: vec![],
        };
        r.take(6)?; // access flags, this, super
        let interfaces = r.short()?;
        r.take(2 * interfaces as usize)?;
        for methods in [false, true] {
            for _ in 0..r.short()? {
                r.short()?;
                let name = class.text(r.short()?)?;
                let desc = class.text(r.short()?)?;
                for _ in 0..r.short()? {
                    let attr = class.text(r.short()?)?;
                    let data = r.block()?;
                    if methods && attr == "Code" {
                        class.methods.push((name, desc, data));
                    }
                }
            }
        }
        Some(class)
    }

    pub fn code(&self, name: &str, desc: &str) -> Option<&'a [u8]> {
        let (_, _, data) = self
            .methods
            .iter()
            .find(|(n, d, _)| *n == name && *d == desc)?;
        let mut r = Reader(data);
        if r.short()? > 16 || r.short()? > 8 {
            return None;
        }
        let code = r.block()?;
        (r.short()? == 0).then_some(code) // no exception handlers
    }
}

#[test]
fn rejects_bad_archives_and_unknown_classes() {
    use std::io::Write;
    assert!(rock(b"not a zip").is_none());
    let mut jar = zip::ZipWriter::new(Cursor::new(Vec::new()));
    jar.start_file("app/Rock.class", zip::write::SimpleFileOptions::default())
        .unwrap();
    jar.write_all(&[0xca, 0xfe, 0xba, 0xbe]).unwrap();
    assert!(rock(&jar.finish().unwrap().into_inner()).is_none());
}
