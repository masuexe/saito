pub fn rom() -> Vec<u8> {
    let mut d = vec![0; 0x800000];
    d[0xac..0xb0].copy_from_slice(b"A89J");
    for id in 0..249 {
        let base = 0x2a1ae0 + id * 16;
        let ap: u16 = match id {
            4 | 239 => 30,
            52 => 20,
            6 | 68 => 60,
            31 => 90,
            5 | 119 | 200 => 50,
            16 => 10,
            _ => 0,
        };
        d[base + 4..base + 6].copy_from_slice(&ap.to_le_bytes());
        let mb: u16 = match id {
            200 => 170,
            201 => 100,
            202 => 350,
            2 => 81,
            3 => 80,
            _ => 30,
        };
        d[base + 6..base + 8].copy_from_slice(&mb.to_le_bytes());
        let addr = 0x2a6248 + id * 4;
        d[addr..addr + 4].copy_from_slice(&0x08140000u32.to_le_bytes());
    }
    d[0x140000..0x140004].copy_from_slice(&[11, 0, 1, 0x80]);
    d
}
