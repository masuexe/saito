use doja_compat::Game;
use std::io::Write;

// Two pixels and a nonzero transparent index. No game data needed.
fn sheet() -> Vec<u8> {
    let mut gif = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut gif, 2, 1, &[1, 2, 3, 4, 5, 6]).unwrap();
        let frame = gif::Frame {
            width: 2,
            height: 1,
            transparent: Some(1),
            buffer: vec![1, 0].into(),
            ..Default::default()
        };
        encoder.write_frame(&frame).unwrap();
    }
    gif
}

pub fn archive(bytes: &[u8], descriptor: bool) -> Vec<u8> {
    let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(bytes).unwrap();
    let data = encoder.finish().unwrap();
    let mut header = b"PK\x03\x04\x14\0\0\0\x08\0".to_vec();
    header.resize(14, 0);
    let mut fields = crc32fast::hash(bytes).to_le_bytes().to_vec();
    fields.extend((data.len() as u32).to_le_bytes());
    fields.extend((bytes.len() as u32).to_le_bytes());
    if descriptor {
        header[6] = 8;
        header.resize(26, 0);
    } else {
        header.extend(&fields);
    }
    header.extend(b"\x08\0\0\0data.dat");
    header.extend(data);
    if descriptor {
        header.extend(b"PK\x07\x08");
        header.extend(fields);
    }
    header
}

pub fn fixture(game: Game) -> Vec<u8> {
    let mut sp = vec![
        0;
        match game {
            Game::Pon => 3544,
            Game::Lon => 3664,
        }
    ];
    // Include a signature inside the save area; it must never select the base.
    sp[500..504].copy_from_slice(b"PK\x03\x04");
    sp[..4].copy_from_slice(&4u32.to_be_bytes());
    sp.extend(b"PK\x03\x04");
    let gif = sheet();
    for (index, count) in game.image_counts().into_iter().enumerate() {
        let mut data = (gif.len() as u32).to_be_bytes().repeat(count);
        data.extend(gif.repeat(count));
        if index != 0 {
            data = archive(&data, index == 2);
        }
        let offset = (index + 1) * 4;
        sp[offset..offset + 4].copy_from_slice(&(data.len() as u32).to_be_bytes());
        sp.extend(data);
    }
    sp.resize(game.payload_len(), 0);
    sp
}
