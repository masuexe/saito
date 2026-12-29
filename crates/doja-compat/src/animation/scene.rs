use super::{AnimationBank, Cut, ImageBank};
use crate::IndexedImage;

const SIDE: usize = 240;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    col: u8,
    row: u8,
}

impl Cell {
    pub fn new(col: u8, row: u8) -> Option<Self> {
        (col < 6 && row < 3).then_some(Self { col, row })
    }
    pub fn coordinates(self) -> [u8; 2] {
        [self.col, self.row]
    }
    pub fn origin(self) -> [i32; 2] {
        [40 * i32::from(self.col), 105 + 24 * i32::from(self.row)]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Panel {
    right: bool,
    terrain: Option<u8>,
}

impl Panel {
    /// Raw BtPanel.jou. -1 omits the overlay.
    pub fn new(right: bool, jou: i8) -> Option<Self> {
        (-1..=7).contains(&jou).then_some(Self {
            right,
            terrain: jou.try_into().ok(),
        })
    }

    pub fn right(self) -> bool {
        self.right
    }

    pub fn terrain(self) -> Option<u8> {
        self.terrain
    }

    fn cuts(self, bottom: bool) -> impl Iterator<Item = usize> {
        let base = if self.right { 10 } else { 0 };
        let overlay = self
            .terrain
            .map(|t| 2 + usize::from(t) + if t < 3 { base } else { 0 });
        [Some(base), bottom.then_some(base + 1), overlay]
            .into_iter()
            .flatten()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field(pub [[Panel; 6]; 3]);

impl Default for Field {
    fn default() -> Self {
        Self(
            [std::array::from_fn(|x| Panel {
                right: x >= 3,
                terrain: Some(1),
            }); 3],
        )
    }
}

/// One rectangular draw in layer order, before clipping.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blit {
    pub table: usize,
    pub source: [u16; 4],
    pub position: [i32; 2],
    pub flip_x: bool,
    pub flip_y: bool,
}

impl Cut {
    fn place(self, table: usize, cell: Cell, offset: [i16; 2], flip: u8, mirrored: bool) -> Blit {
        let [x, y] = cell.origin();
        let w = i32::from(self.width);
        let h = i32::from(self.height);
        // drawImg6 shifts the anchor for a flipped layer before reflecting
        // the entire pose in the 40-pixel cell.
        let dx = i32::from(self.dx) + i32::from(offset[0]) + if flip == 1 { w } else { 0 };
        let dy = i32::from(self.dy) + i32::from(offset[1]) + if flip == 2 { h } else { 0 };
        Blit {
            table,
            source: [self.x, self.y, self.width, self.height],
            position: [x + if mirrored { 40 - dx - w } else { dx }, y + dy],
            flip_x: mirrored ^ (flip == 1),
            flip_y: flip == 2,
        }
    }
}

impl AnimationBank {
    /// None for a missing or completed motion. An empty iterator represents
    /// a valid blank frame and must not stop the animation.
    pub fn pose(
        &self,
        id: usize,
        tick: usize,
        cell: Cell,
        mirrored: bool,
    ) -> Option<impl Iterator<Item = Blit> + '_> {
        let motion = self.motions.get(id)?;
        let frame = motion.frame_at(tick)?;
        Some(motion.layers.iter().filter_map(move |layer| {
            let table = &self.tables[layer.table];
            let step = table.sequences[layer.sequence][frame];
            let cut = table.cuts[step.cut?];
            (cut.width > 0 && cut.height > 0)
                .then(|| cut.place(layer.table, cell, [step.dx, step.dy], layer.flip, mirrored))
        }))
    }
}

/// 240 × 240 straight RGBA. Palette changes are local to a single draw.
pub struct Surface<'a> {
    animations: &'a AnimationBank,
    images: &'a ImageBank,
    pixels: Vec<[u8; 4]>,
}

impl<'a> Surface<'a> {
    pub fn new(animations: &'a AnimationBank, images: &'a ImageBank) -> Option<Self> {
        (animations.game() == images.game()).then(|| Self {
            animations,
            images,
            pixels: vec![[0; 4]; SIDE * SIDE],
        })
    }

    pub fn pixels(&self) -> &[[u8; 4]] {
        &self.pixels
    }
    pub fn clear(&mut self, rgba: [u8; 4]) {
        self.pixels.fill(rgba);
    }

    /// Draw the static panel pass. The caller supplies the backing colour.
    pub fn draw_field(&mut self, field: &Field, back: [u8; 4]) {
        let table = self.animations.game.image_counts()[0];
        let cuts = &self.animations.tables[table].cuts;
        let sheet = &self.images.group(2).unwrap()[0];
        for (row, panels) in field.0.iter().enumerate() {
            for (col, panel) in panels.iter().enumerate() {
                let cell = Cell {
                    col: col as u8,
                    row: row as u8,
                };
                let [x, y] = cell.origin().map(|v| v as usize);
                for line in y..y + 24 {
                    let start = line * SIDE + x;
                    self.pixels[start..start + 40].fill(back);
                }
                for index in panel.cuts(row == 2) {
                    self.paint(
                        sheet,
                        cuts[index].place(table, cell, [0, 0], 0, false),
                        None,
                    );
                }
            }
        }
    }

    /// Returns false only for an unknown or completed motion.
    pub fn draw_motion(&mut self, id: usize, tick: usize, cell: Cell, mirrored: bool) -> bool {
        self.draw_pose(id, tick, cell, mirrored, 0, None)
    }

    pub fn draw_actor(
        &mut self,
        id: usize,
        tick: usize,
        cell: Cell,
        mirrored: bool,
        form: crate::pon::Trance,
    ) {
        let palette = self
            .images
            .forms
            .as_ref()
            .and_then(|forms| forms.get(usize::from(form.element)));
        self.draw_pose(id, tick, cell, mirrored, 0, palette);
        if (21..40).contains(&form.frame)
            && let Some(&motion) = [0, 217, 196, 191, 202, 212, 207].get(usize::from(form.target))
        {
            let offset = i32::from(40 - form.frame) * 3;
            for dx in [-offset, offset] {
                self.draw_pose(motion, 0, cell, dx < 0, dx, None);
            }
        }
    }

    fn draw_pose(
        &mut self,
        id: usize,
        tick: usize,
        cell: Cell,
        mirrored: bool,
        dx: i32,
        palette: Option<&[[u8; 3]; 16]>,
    ) -> bool {
        let Some(pose) = self.animations.pose(id, tick, cell, mirrored) else {
            return false;
        };
        let sheets = self.images.group(1).unwrap();
        for mut layer in pose {
            layer.position[0] += dx;
            self.paint(
                &sheets[layer.table],
                layer,
                palette.filter(|_| layer.table == 0),
            );
        }
        true
    }

    fn paint(&mut self, sheet: &IndexedImage, blit: Blit, palette: Option<&[[u8; 3]; 16]>) {
        let (width, height) = sheet.dimensions();
        if (width, height) == (1, 1) {
            return;
        } // LoN placeholder slots
        let [sx, sy, w, h] = blit.source;
        let [x, y] = blit.position;
        // Clip source and destination independently. A flipped crop still
        // reflects around the original rectangle, including any overhang.
        for j in 0..h.min(height.saturating_sub(sy)) {
            let dy = y + i32::from(if blit.flip_y { h - 1 - j } else { j });
            if !(0..SIDE as i32).contains(&dy) {
                continue;
            }
            let row = usize::from(sy + j) * usize::from(width);
            for i in 0..w.min(width.saturating_sub(sx)) {
                let dx = x + i32::from(if blit.flip_x { w - 1 - i } else { i });
                if !(0..SIDE as i32).contains(&dx) {
                    continue;
                }
                let index = sheet.indices()[row + usize::from(sx + i)];
                let mut color = sheet.palette()[usize::from(index)];
                if let Some(rgb) = palette.and_then(|p| p.get(usize::from(index))) {
                    color[..3].copy_from_slice(rgb);
                }
                if color[3] != 0 {
                    self.pixels[dy as usize * SIDE + dx as usize] = color;
                }
            }
        }
    }
}
