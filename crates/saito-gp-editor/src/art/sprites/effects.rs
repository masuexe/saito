//! One sampled OBJ layer per effect, from battle-assets/effect_frames.json.
//! These are placement and flip attributes only. All art stays in the ROM.
use super::{Bank, Facings, Part, canvas, facings, palette};
use slint::Image;

type Obj = (u16, u16, u16);
// Frame 5925
const SHOT: &[Obj] = &[
    (0x1033, 0x40a6, 0x6610),
    (0x503f, 0x2054, 0x2540),
    (0x1037, 0x6064, 0x2500),
    (0x5027, 0x0054, 0x2540),
    (0x1027, 0x4064, 0x2500),
];
// Frame 7065
const NEEDLES: &[Obj] = &[
    (0x1033, 0x0041, 0x25c8),
    (0x1023, 0x4049, 0x25a2),
    (0x5033, 0x0049, 0x2588),
    (0x103a, 0x6049, 0x25a2),
    (0x5032, 0x4059, 0x2504),
    (0x5032, 0x4059, 0x2500),
];
// Frame 8703
const CHARGE: &[Obj] = &[
    (0x1036, 0x4036, 0x2504),
    (0x103e, 0xb03e, 0x2500),
    (0x103e, 0xa01e, 0x2580),
    (0x101e, 0x903e, 0x2580),
    (0x101e, 0x801e, 0x2500),
];
// Frame 7769
const SATELLITE: &[Obj] = &[
    (0x5038, 0x30c0, 0x6698),
    (0x9040, 0x30b8, 0x661a),
    (0x1040, 0x70c0, 0x6616),
    (0x5038, 0x20a0, 0x6698),
    (0x9040, 0x20b0, 0x661a),
    (0x1040, 0x60a0, 0x6616),
    (0x5030, 0x10c0, 0x6698),
    (0x9020, 0x10b8, 0x661a),
    (0x1020, 0x50c0, 0x6616),
    (0x1030, 0x40b0, 0x6618),
    (0x5030, 0x00a0, 0x6698),
    (0x9020, 0x00b0, 0x661a),
    (0x1020, 0x40a0, 0x6616),
];

#[derive(Clone, Copy)]
pub(crate) enum Effect {
    Shot,
    Needles,
    Charge,
    Satellite,
}

fn layer(rom: &[u8], effect: Effect) -> Option<Facings> {
    use exegp_compat::Region;
    let [shot, colors, needles, charge, satellite, satellite_colors] =
        match Region::from_rom(rom).ok()? {
            Region::Japan => [0x3c7ce0, 0x3c7d30, 0x3dda84, 0x3fb7a4, 0x4273c8, 0x427ebc],
            Region::Us => [0x3b7328, 0x3b7378, 0x3cd0cc, 0x3eadec, 0x415d50, 0x416844],
        };
    let (bank, objects, base, origin) = match effect {
        Effect::Shot => (
            Bank::read(rom.get(shot..)?, Some(rom.get(colors..)?))?,
            SHOT,
            0x100,
            28,
        ),
        Effect::Needles => (Bank::read(rom.get(needles..)?, None)?, NEEDLES, 0x100, 28),
        Effect::Charge => (
            Bank::read(rom.get(charge..)?, Some(rom.get(colors..)?))?,
            CHARGE,
            0x100,
            28,
        ),
        // Only the final eight 0x160-byte upload blocks are referenced
        // by the thirteen pieces in this sample. They start at tile 0x210.
        Effect::Satellite => (
            Bank {
                tiles: rom.get(satellite..satellite + 8 * 0x160)?,
                chunk: 0x160,
                colors: palette(rom.get(satellite_colors + 12..)?)?,
            },
            SATELLITE,
            0x210,
            117,
        ),
    };
    let mut pixels = canvas();
    for &(a, b, c) in objects.iter().rev() {
        // Some OAM entries reference a different tile bank.
        let Some(tile) = usize::from(c & 0x3ff).checked_sub(base) else {
            continue;
        };
        bank.paint(
            &mut pixels,
            Part {
                x: i32::from(b & 511) - origin,
                y: i32::from(a & 255) - 28,
                shape: (a >> 14) as u8,
                size: (b >> 14) as u8,
                tile,
                flip_x: b & 0x1000 != 0,
                flip_y: b & 0x2000 != 0,
            },
        )?;
    }
    let mut pair = facings(pixels);
    if matches!(effect, Effect::Satellite) {
        pair.swap(0, 1);
    }
    Some(pair)
}

pub(crate) struct Effects([Option<Facings>; 4]);

impl Effects {
    pub(crate) fn read(rom: &[u8]) -> Self {
        Self(
            [
                Effect::Shot,
                Effect::Needles,
                Effect::Charge,
                Effect::Satellite,
            ]
            .map(|e| layer(rom, e)),
        )
    }

    pub(crate) fn image(&self, effect: Effect, side: usize) -> Image {
        self.0[effect as usize]
            .as_ref()
            .map(|pair| pair[side].clone())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "local A89J"]
    fn effects_match_the_decoded_layers() {
        let rom = std::fs::read(std::env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        // Charge matches the ROM-only decoder. Six composited screen pixels
        // remain unexplained in the original capture.
        for (e, side, count, crc) in [
            (Effect::Shot, 0, 114, 0x36c187e0),
            (Effect::Needles, 0, 399, 0x42cb1431),
            (Effect::Charge, 0, 350, 0x47768355),
            (Effect::Satellite, 1, 1796, 0xc8e3c918),
        ] {
            let pixels = layer(&rom, e).unwrap()[side].to_rgba8().unwrap();
            assert_eq!(pixels.as_slice().iter().filter(|p| p.a != 0).count(), count);
            assert_eq!(crc32fast::hash(pixels.as_bytes()), crc);
        }
    }
}
