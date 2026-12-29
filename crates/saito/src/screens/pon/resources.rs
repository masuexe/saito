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
    animations: AnimationBank,
    images: ImageBank,
}

impl Resources {
    pub fn read(bytes: &[u8], saved: &[u8]) -> Option<(Self, bool)> {
        let pad = ScratchPad::open(bytes).ok()?;
        let animations = AnimationBank::read(&pad).ok()?;
        let images = ImageBank::read(&pad).ok()?;
        Surface::new(&animations, &images)?;
        let rules = Arc::new(Rules::read(&pad, &animations).ok()?);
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
            },
            reset,
        ))
    }

    pub fn starter(&self) -> Build {
        Build {
            folder: self.rules.catalog().starter().expect("validated starter"),
            hp: 500,
            attack_level: 3,
        }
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
