use macroquad::prelude::*;
use noise::{NoiseFn, Perlin};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BlockType {
    Air,
    Grass,
    Dirt,
    Stone,
    WoodPlank,
    GoldBlock,
}

impl BlockType {
    pub fn color(&self) -> Color {
        match self {
            BlockType::Air => BLANK,
            BlockType::Grass => Color::from_rgba(92, 168, 70, 255),
            BlockType::Dirt => Color::from_rgba(132, 94, 65, 255),
            BlockType::Stone => Color::from_rgba(122, 122, 128, 255),
            BlockType::WoodPlank => Color::from_rgba(170, 132, 78, 255),
            BlockType::GoldBlock => Color::from_rgba(235, 190, 52, 255),
        }
    }
}

pub struct World {
    pub size_x: usize,
    pub size_y: usize,
    pub size_z: usize,
    pub blocks: Vec<BlockType>,
}

impl World {
    pub fn new(seed: u32, low_spec_mode: bool) -> Self {
        let (size_x, size_y, size_z) = if low_spec_mode {
            (20, 10, 20)
        } else {
            (32, 14, 32)
        };

        let perlin = Perlin::new(seed);
        let mut blocks = vec![BlockType::Air; size_x * size_y * size_z];

        for x in 0..size_x {
            for z in 0..size_z {
                let n = perlin.get([x as f64 * 0.14, z as f64 * 0.14]);
                let mut h = ((n + 1.0) * 2.5 + 2.0) as usize;
                h = h.min(size_y - 2);

                for y in 0..=h {
                    let b = if y == h {
                        if (x + z) % 9 == 0 {
                            BlockType::GoldBlock
                        } else {
                            BlockType::Grass
                        }
                    } else if y + 2 >= h {
                        BlockType::Dirt
                    } else {
                        BlockType::Stone
                    };
                    let idx = x + z * size_x + y * size_x * size_z;
                    blocks[idx] = b;
                }
            }
        }

        Self {
            size_x,
            size_y,
            size_z,
            blocks,
        }
    }

    #[inline]
    fn get(&self, x: usize, y: usize, z: usize) -> BlockType {
        let idx = x + z * self.size_x + y * self.size_x * self.size_z;
        self.blocks[idx]
    }

    pub fn draw(&self, low_spec_mode: bool) {
        for x in 0..self.size_x {
            for y in 0..self.size_y {
                for z in 0..self.size_z {
                    let block = self.get(x, y, z);
                    if block == BlockType::Air || !self.is_exposed(x, y, z) {
                        continue;
                    }
                    let pos = vec3(x as f32, y as f32, z as f32);
                    draw_cube(pos, vec3(1.0, 1.0, 1.0), None, block.color());
                    if !low_spec_mode {
                        draw_cube_wires(
                            pos,
                            vec3(1.0, 1.0, 1.0),
                            Color::from_rgba(20, 20, 25, 50),
                        );
                    }
                }
            }
        }
    }

    fn is_exposed(&self, x: usize, y: usize, z: usize) -> bool {
        if x == 0
            || y == 0
            || z == 0
            || x == self.size_x - 1
            || y == self.size_y - 1
            || z == self.size_z - 1
        {
            return true;
        }
        self.get(x + 1, y, z) == BlockType::Air
            || self.get(x - 1, y, z) == BlockType::Air
            || self.get(x, y + 1, z) == BlockType::Air
            || self.get(x, y - 1, z) == BlockType::Air
            || self.get(x, y, z + 1) == BlockType::Air
            || self.get(x, y, z - 1) == BlockType::Air
    }
}
