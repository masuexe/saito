use doja_compat::{
    ImageBank, ScratchPad,
    animation::{AnimationBank, Cell, Field, Surface},
    pon::{
        folder::Chip,
        session::{Build, Rules, Session},
    },
};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::sync::Arc;

pub(super) struct Resources {
    pub rules: Arc<Rules>,
    pub catalog: Vec<Chip>,
    pub build: Build,
    pub portrait: Image,
    pub programs: Vec<(String, String)>,
    animations: AnimationBank,
    images: ImageBank,
    badges: std::collections::HashMap<u8, Image>,
}

pub(crate) fn room_portraits(bytes: &[u8]) -> Option<[Image; 2]> {
    let pad = ScratchPad::open(bytes).ok()?;
    let animations = AnimationBank::read(&pad).ok()?;
    let images = ImageBank::read(&pad).ok()?;
    // As in scene(), the native pose faces left, so only P1 needs mirroring.
    Some([
        standing_pose(&animations, &images, true)?,
        standing_pose(&animations, &images, false)?,
    ])
}

fn standing_pose(animations: &AnimationBank, images: &ImageBank, mirrored: bool) -> Option<Image> {
    let mut surface = Surface::new(animations, images)?;
    // Use the same local standing pose as the battle, with a transparent background.
    surface.draw_actor(0, 0, Cell::new(2, 1)?, mirrored, Default::default());
    let mut portrait = SharedPixelBuffer::<Rgba8Pixel>::new(80, 80);
    for (row, src) in portrait
        .make_mut_bytes()
        .chunks_exact_mut(80 * 4)
        .zip(surface.pixels().chunks_exact(240).skip(84))
    {
        row.copy_from_slice(src[60..140].as_flattened());
    }
    Some(Image::from_rgba8(portrait))
}

impl Resources {
    pub fn read(bytes: &[u8], saved: &[u8]) -> Option<(Self, bool)> {
        let pad = ScratchPad::open(bytes).ok()?;
        let animations = AnimationBank::read(&pad).ok()?;
        let images = ImageBank::read(&pad).ok()?;
        let portrait = standing_pose(&animations, &images, true)?;
        let programs = pad.navicust_programs().unwrap_or_default();
        let rules = Arc::new(Rules::read(&pad, &animations).ok()?);
        let badges = rules
            .catalog()
            .entries()
            .iter()
            .map(|info| (info.id, chip_badge(info)))
            .collect();
        let catalog = rules
            .catalog()
            .entries()
            .iter()
            .filter(|info| rules.supports(info.id.into()))
            .flat_map(|info| {
                info.codes
                    .iter()
                    .map(move |&code| Chip { id: info.id, code })
            })
            .collect();
        let decoded = Build::decode(&rules, saved);
        let reset = !saved.is_empty() && decoded.is_none();
        let build = decoded.unwrap_or(Build {
            navicust: Default::default(),
            folder: rules.catalog().starter().ok()?,
            hp: 500,
            attack_level: 3,
        });
        rules.valid(&build).then_some((
            Self {
                rules,
                catalog,
                build,
                animations,
                images,
                badges,
                programs,
                portrait,
            },
            reset,
        ))
    }

    pub fn starter(&self) -> Build {
        Build {
            navicust: Default::default(),
            folder: self.rules.catalog().starter().expect("validated starter"),
            hp: 500,
            attack_level: 3,
        }
    }

    pub fn chip_badge(&self, chip: Chip) -> Image {
        self.badges[&chip.id].clone()
    }

    pub fn chip(&self, c: Chip) -> String {
        let info = self.rules.catalog().lookup(c).expect("validated folder");
        format!("{}  {}   {}", info.name, c.letter().unwrap(), info.power)
    }

    pub fn name(&self, id: u16) -> String {
        self.rules
            .catalog()
            .info(id.try_into().unwrap_or(0))
            .map(|i| i.name.clone())
            .unwrap_or_else(|| {
                format!(
                    "PA {}",
                    id.saturating_sub(if self.rules.game() == doja_compat::Game::Lon {
                        227
                    } else {
                        180
                    })
                )
            })
    }

    pub fn scene(&self, game: Option<&Session>, now: usize) -> Image {
        let mut surface = Surface::new(&self.animations, &self.images).unwrap();
        let default = Field::default();
        surface.draw_field(game.map_or(&default, |g| &g.duel().arena.field), [0; 4]);
        let last = game.and_then(Session::last);
        if let Some(g) = game {
            for cube in g.duel().cubes() {
                surface.draw_motion(93, 0, cube.cell, cube.owner == 0);
            }
        }
        for i in 0..2 {
            let (motion, tick, cell) = if let Some(update) = last {
                let f = update.frames[i];
                if f.invulnerable > 0 && now % 4 == 1 && !f.hit {
                    continue;
                }
                (f.motion, f.tick, f.cell)
            } else {
                (
                    0,
                    if self.rules.game() == doja_compat::Game::Lon {
                        0
                    } else {
                        now
                    },
                    Cell::new([1, 4][i], 1).unwrap(),
                )
            };
            surface.draw_actor(
                motion,
                tick,
                cell,
                i == 0,
                game.map(|g| g.duel().forms()[i]).unwrap_or_default(),
            );
        }
        let mut pixels = SharedPixelBuffer::<Rgba8Pixel>::new(240, 240);
        pixels
            .make_mut_bytes()
            .copy_from_slice(surface.pixels().as_flattened());
        if let Some(g) = game {
            let frames = g.duel().forms().map(|f| f.frame);
            if frames.iter().any(|&t| t != 0) {
                let data = pixels.make_mut_bytes();
                if frames.iter().any(|t| matches!(t,40..=47|106..=114)) {
                    data.fill(255);
                }
                for row in data
                    .chunks_exact_mut(240 * 4)
                    .enumerate()
                    .filter(|(i, _)| !(40..200).contains(i))
                    .map(|(_, row)| row)
                {
                    for pixel in row.as_chunks_mut::<4>().0 {
                        *pixel = [0, 0, 0, 255];
                    }
                }
            }
        }
        Image::from_rgba8(pixels)
    }
}

// The two games have different graphics banks. Use the catalog number as a
// stable visual identifier until each has a verified mapping to the chip art.
fn chip_badge(info: &doja_compat::pon::folder::Info) -> Image {
    use doja_compat::pon::folder::Class;
    const DIGITS: [[u8; 5]; 10] = [
        [7, 5, 5, 5, 7],
        [2, 6, 2, 2, 7],
        [7, 1, 7, 4, 7],
        [7, 1, 7, 1, 7],
        [5, 5, 7, 1, 1],
        [7, 4, 7, 1, 7],
        [7, 4, 7, 5, 7],
        [7, 1, 2, 2, 2],
        [7, 5, 7, 5, 7],
        [7, 5, 7, 1, 7],
    ];
    let frame = match info.class() {
        Class::Standard => [89, 205, 229, 255],
        Class::Mega => [232, 139, 255, 255],
        Class::Giga => [255, 197, 68, 255],
    };
    let mut image = SharedPixelBuffer::<Rgba8Pixel>::new(16, 16);
    let digits = [info.id / 100, info.id / 10 % 10, info.id % 10];
    for (i, pixel) in image.make_mut_bytes().chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % 16, i / 16);
        let color = match (x, y) {
            (0 | 15, 3..=12) | (1..=14, 2 | 12..=13) => frame,
            (2..=12, 5..=9)
                if (x - 2) % 4 < 3
                    && DIGITS[digits[(x - 2) / 4] as usize][y - 5] & (4 >> ((x - 2) % 4)) != 0 =>
            {
                [255; 4]
            }
            (1..=14, 3..=11) => [9, 37, 65, 255],
            _ => [0; 4],
        };
        pixel.copy_from_slice(&color);
    }
    Image::from_rgba8(image)
}
