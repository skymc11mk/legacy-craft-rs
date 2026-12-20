// ============================================================================
// LEGACY CRAFT RS v0.4.0
// Single-file voxel sandbox inspired by Minecraft Legacy Console Edition
// ============================================================================

use macroquad::prelude::*;
use noise::{NoiseFn, Perlin};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

const CHUNK_SIZE: usize = 16;
const CHUNK_HEIGHT: usize = 64;
const SAVE_DIR: &str = ".legacy_craft";

// ==================== BLOCK TYPES ====================
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[repr(u8)]
enum BlockType {
    Air = 0,
    Grass = 1,
    Dirt = 2,
    Stone = 3,
    WoodPlank = 4,
    GoldBlock = 5,
    Water = 6,
    Wood = 7,
    Leaves = 8,
    Sand = 9,
}

impl BlockType {
    fn color(self) -> Color {
        match self {
            BlockType::Air => BLANK,
            BlockType::Grass => Color::new(0.36, 0.66, 0.27, 1.0),
            BlockType::Dirt => Color::new(0.52, 0.37, 0.25, 1.0),
            BlockType::Stone => Color::new(0.48, 0.48, 0.50, 1.0),
            BlockType::WoodPlank => Color::new(0.67, 0.52, 0.31, 1.0),
            BlockType::GoldBlock => Color::new(0.92, 0.75, 0.20, 1.0),
            BlockType::Water => Color::new(0.22, 0.50, 0.85, 0.72),
            BlockType::Wood => Color::new(0.42, 0.30, 0.18, 1.0),
            BlockType::Leaves => Color::new(0.20, 0.48, 0.18, 1.0),
            BlockType::Sand => Color::new(0.85, 0.80, 0.55, 1.0),
        }
    }

    fn is_solid(self) -> bool {
        !matches!(self, BlockType::Air | BlockType::Water)
    }

    fn is_liquid(self) -> bool {
        matches!(self, BlockType::Water)
    }
}

// ==================== CHUNK ====================
#[derive(Clone, Serialize, Deserialize)]
struct Chunk {
    cx: i32,
    cz: i32,
    blocks: Vec<BlockType>,
}

impl Chunk {
    fn new(cx: i32, cz: i32, seed: u32) -> Self {
        let perlin = Perlin::new(seed);
        let mut blocks = vec![BlockType::Air; CHUNK_SIZE * CHUNK_HEIGHT * CHUNK_SIZE];

        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                let wx = cx as f64 * CHUNK_SIZE as f64 + x as f64;
                let wz = cz as f64 * CHUNK_SIZE as f64 + z as f64;

                let base_noise = perlin.get([wx * 0.018, wz * 0.018]);
                let detail_noise = perlin.get([wx * 0.06, wz * 0.06]) * 0.25;
                let raw_h = ((base_noise + detail_noise + 1.0) * 11.0 + 6.0) as usize;
                let h = raw_h.min(CHUNK_HEIGHT - 8);

                for y in 0..=h {
                    let block = if y == h {
                        if h <= 10 {
                            BlockType::Sand
                        } else {
                            BlockType::Grass
                        }
                    } else if y + 3 >= h {
                        if h <= 10 {
                            BlockType::Sand
                        } else {
                            BlockType::Dirt
                        }
                    } else {
                        BlockType::Stone
                    };
                    blocks[Self::idx(x, y, z)] = block;
                }

                // Water lakes/sea level
                let sea_level = 10;
                if h < sea_level {
                    for y in h + 1..=sea_level {
                        blocks[Self::idx(x, y, z)] = BlockType::Water;
                    }
                }

                // Trees on grass above water
                if h > 12 && h + 7 < CHUNK_HEIGHT {
                    let tree_hash = (x as i32 * 374761393 + z as i32 * 668265263 + cx * 144269 + cz * 97)
                        .rem_euclid(997);
                    if tree_hash == 0 {
                        for ty in 1..=4 {
                            blocks[Self::idx(x, h + ty, z)] = BlockType::Wood;
                        }
                        for dy in 3..=5 {
                            let radius = if dy == 5 { 0 } else { 1 };
                            for dx in -radius..=radius {
                                for dz in -radius..=radius {
                                    if dx == 0 && dz == 0 && dy < 5 {
                                        continue;
                                    }
                                    let lx = (x as i32 + dx).clamp(0, CHUNK_SIZE as i32 - 1) as usize;
                                    let lz = (z as i32 + dz).clamp(0, CHUNK_SIZE as i32 - 1) as usize;
                                    let ly = h + dy;
                                    if ly < CHUNK_HEIGHT {
                                        let idx = Self::idx(lx, ly, lz);
                                        if blocks[idx] == BlockType::Air {
                                            blocks[idx] = BlockType::Leaves;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        Chunk { cx, cz, blocks }
    }

    #[inline]
    fn idx(x: usize, y: usize, z: usize) -> usize {
        x + z * CHUNK_SIZE + y * CHUNK_SIZE * CHUNK_SIZE
    }

    fn get(&self, x: usize, y: usize, z: usize) -> BlockType {
        if y >= CHUNK_HEIGHT || x >= CHUNK_SIZE || z >= CHUNK_SIZE {
            return BlockType::Air;
        }
        self.blocks[Self::idx(x, y, z)]
    }

    fn set(&mut self, x: usize, y: usize, z: usize, block: BlockType) {
        if y < CHUNK_HEIGHT && x < CHUNK_SIZE && z < CHUNK_SIZE {
            self.blocks[Self::idx(x, y, z)] = block;
        }
    }
}

// ==================== ENTITIES ====================
#[derive(Clone)]
struct Entity {
    pos: Vec3,
    kind: u8,
    phase: f32,
}

// ==================== WORLD ====================
struct World {
    seed: u32,
    render_distance: i32,
    chunks: HashMap<(i32, i32), Chunk>,
    entities: Vec<Entity>,
}

impl World {
    fn new(seed: u32, render_distance: i32) -> Self {
        let mut w = Self {
            seed,
            render_distance,
            chunks: HashMap::new(),
            entities: Vec::new(),
        };
        for i in 0..24 {
            w.entities.push(Entity {
                pos: vec3((i * 6 - 40) as f32, 25.0, ((i * 11) % 80 - 40) as f32),
                kind: (i % 2) as u8,
                phase: i as f32 * 0.7,
            });
        }
        w
    }

    fn get_chunk(&self, cx: i32, cz: i32) -> Option<&Chunk> {
        self.chunks.get(&(cx, cz))
    }

    fn get_chunk_mut(&mut self, cx: i32, cz: i32) -> Option<&mut Chunk> {
        self.chunks.get_mut(&(cx, cz))
    }

    fn load_chunk(&mut self, cx: i32, cz: i32) {
        if !self.chunks.contains_key(&(cx, cz)) {
            self.chunks.insert((cx, cz), Chunk::new(cx, cz, self.seed));
        }
    }

    fn update_chunks_around(&mut self, px: f32, pz: f32) {
        let pcx = (px / CHUNK_SIZE as f32).floor() as i32;
        let pcz = (pz / CHUNK_SIZE as f32).floor() as i32;
        let load_rd = self.render_distance + 1;

        for dx in -load_rd..=load_rd {
            for dz in -load_rd..=load_rd {
                self.load_chunk(pcx + dx, pcz + dz);
            }
        }

        let keep_rd = self.render_distance + 3;
        self.chunks.retain(|&(cx, cz), _| {
            (cx - pcx).abs() <= keep_rd && (cz - pcz).abs() <= keep_rd
        });
    }

    fn get_block(&self, wx: i32, wy: i32, wz: i32) -> BlockType {
        if wy < 0 || wy as usize >= CHUNK_HEIGHT {
            return BlockType::Air;
        }
        let cx = wx.div_euclid(CHUNK_SIZE as i32);
        let cz = wz.div_euclid(CHUNK_SIZE as i32);
        let lx = wx.rem_euclid(CHUNK_SIZE as i32) as usize;
        let lz = wz.rem_euclid(CHUNK_SIZE as i32) as usize;
        self.get_chunk(cx, cz)
            .map(|c| c.get(lx, wy as usize, lz))
            .unwrap_or(BlockType::Air)
    }

    fn set_block(&mut self, wx: i32, wy: i32, wz: i32, block: BlockType) {
        if wy < 0 || wy as usize >= CHUNK_HEIGHT {
            return;
        }
        let cx = wx.div_euclid(CHUNK_SIZE as i32);
        let cz = wz.div_euclid(CHUNK_SIZE as i32);
        let lx = wx.rem_euclid(CHUNK_SIZE as i32) as usize;
        let lz = wz.rem_euclid(CHUNK_SIZE as i32) as usize;
        if let Some(c) = self.get_chunk_mut(cx, cz) {
            c.set(lx, wy as usize, lz, block);
        }
    }

    fn get_surface_y(&self, wx: i32, wz: i32) -> f32 {
        for wy in (0..CHUNK_HEIGHT as i32).rev() {
            if self.get_block(wx, wy, wz).is_solid() {
                return wy as f32 + 1.0;
            }
        }
        12.0
    }

    fn draw_entities(&self) {
        let t = get_time() as f32;
        for e in &self.entities {
            let offset = vec3(
                (t * 0.6 + e.phase).sin() * 2.5,
                0.0,
                (t * 0.4 + e.phase).cos() * 2.5,
            );
            let pos = e.pos + offset;
            let color = match e.kind {
                0 => Color::new(0.93, 0.68, 0.75, 1.0),
                _ => Color::new(0.90, 0.90, 0.88, 1.0),
            };
            draw_cube(pos, vec3(0.8, 0.6, 0.8), None, color);
            draw_cube(pos + vec3(0.0, 0.45, 0.0), vec3(0.45, 0.45, 0.45), None, color);
        }
    }
}

// ==================== PLAYER ====================
struct Player {
    pos: Vec3,
    velocity: Vec3,
    yaw: f32,
    pitch: f32,
    on_ground: bool,
}

impl Player {
    fn new() -> Self {
        Self {
            pos: vec3(8.0, 45.0, 8.0),
            velocity: Vec3::ZERO,
            yaw: 0.0,
            pitch: -0.2,
            on_ground: false,
        }
    }

    fn forward(&self) -> Vec3 {
        vec3(
            self.yaw.cos() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.sin() * self.pitch.cos(),
        )
        .normalize()
    }

    fn update(
        &mut self,
        dt: f32,
        world: &World,
        move_vec: Vec2,
        touch_look: Vec2,
        mouse_look: Vec2,
        jump_pressed: bool,
    ) {
        let speed = 5.5;
        let gravity = -22.0;
        let jump_force = 8.6;

        if is_key_down(KeyCode::Left) {
            self.yaw -= 2.0 * dt;
        }
        if is_key_down(KeyCode::Right) {
            self.yaw += 2.0 * dt;
        }
        if is_key_down(KeyCode::Up) {
            self.pitch = (self.pitch + 2.0 * dt).min(1.45);
        }
        if is_key_down(KeyCode::Down) {
            self.pitch = (self.pitch - 2.0 * dt).max(-1.45);
        }
        self.yaw += mouse_look.x * 0.004;
        self.pitch = (self.pitch - mouse_look.y * 0.004).clamp(-1.45, 1.45);
        self.yaw += touch_look.x * 2.0 * dt;
        self.pitch = (self.pitch + touch_look.y * 2.0 * dt).clamp(-1.45, 1.45);

        let flat_fwd = vec3(self.yaw.cos(), 0.0, self.yaw.sin()).normalize();
        let right = vec3(-flat_fwd.z, 0.0, flat_fwd.x);

        let mut mv = Vec3::ZERO;
        if is_key_down(KeyCode::W) {
            mv += flat_fwd;
        }
        if is_key_down(KeyCode::S) {
            mv -= flat_fwd;
        }
        if is_key_down(KeyCode::D) {
            mv += right;
        }
        if is_key_down(KeyCode::A) {
            mv -= right;
        }
        mv += flat_fwd * move_vec.y + right * move_vec.x;

        if mv.length_squared() > 0.01 {
            let d = mv.normalize();
            self.velocity.x = d.x * speed;
            self.velocity.z = d.z * speed;
        } else {
            self.velocity.x = 0.0;
            self.velocity.z = 0.0;
        }

        let want_jump = is_key_down(KeyCode::Space) || jump_pressed || move_vec.y > 0.9;
        if want_jump && self.on_ground {
            self.velocity.y = jump_force;
            self.on_ground = false;
        }

        self.velocity.y += gravity * dt;

        let next_x = self.pos.x + self.velocity.x * dt;
        let next_z = self.pos.z + self.velocity.z * dt;
        let step_h = world.get_surface_y(next_x.floor() as i32, next_z.floor() as i32);
        if step_h <= self.pos.y + 1.15 {
            self.pos.x = next_x;
            self.pos.z = next_z;
        }

        self.pos.y += self.velocity.y * dt;
        let ground = world.get_surface_y(self.pos.x.floor() as i32, self.pos.z.floor() as i32);

        if self.pos.y <= ground {
            self.pos.y = ground;
            self.velocity.y = 0.0;
            self.on_ground = true;
        } else {
            self.on_ground = false;
        }

        if self.pos.y < -15.0 {
            self.pos = vec3(8.0, 50.0, 8.0);
            self.velocity = Vec3::ZERO;
        }
    }

    fn try_break(&mut self, world: &mut World) -> Option<(i32, i32)> {
        let target = self.pos + vec3(0.0, 1.62, 0.0) + self.forward() * 4.5;
        let wx = target.x.floor() as i32;
        let wy = target.y.floor() as i32;
        let wz = target.z.floor() as i32;
        let b = world.get_block(wx, wy, wz);
        if b.is_solid() {
            world.set_block(wx, wy, wz, BlockType::Air);
            return Some((
                wx.div_euclid(CHUNK_SIZE as i32),
                wz.div_euclid(CHUNK_SIZE as i32),
            ));
        }
        None
    }

    fn try_place(&mut self, world: &mut World, block: BlockType) -> Option<(i32, i32)> {
        if block == BlockType::Air {
            return None;
        }
        let target = self.pos + vec3(0.0, 1.62, 0.0) + self.forward() * 4.5;
        let wx = target.x.floor() as i32;
        let wy = target.y.floor() as i32;
        let wz = target.z.floor() as i32;
        if world.get_block(wx, wy, wz) == BlockType::Air {
            world.set_block(wx, wy, wz, block);
            return Some((
                wx.div_euclid(CHUNK_SIZE as i32),
                wz.div_euclid(CHUNK_SIZE as i32),
            ));
        }
        None
    }
}

// ==================== INVENTORY ====================
struct Inventory {
    selected: usize,
    slots: [BlockType; 9],
}

impl Inventory {
    fn new() -> Self {
        Self {
            selected: 0,
            slots: [
                BlockType::Stone,
                BlockType::Grass,
                BlockType::Dirt,
                BlockType::Wood,
                BlockType::WoodPlank,
                BlockType::Leaves,
                BlockType::GoldBlock,
                BlockType::Sand,
                BlockType::Water,
            ],
        }
    }

    fn selected_block(&self) -> BlockType {
        self.slots[self.selected.min(self.slots.len() - 1)]
    }

    fn handle_hotbar_input(&mut self, sw: f32, sh: f32) -> bool {
        if is_key_pressed(KeyCode::Key1) { self.selected = 0; return true; }
        if is_key_pressed(KeyCode::Key2) { self.selected = 1; return true; }
        if is_key_pressed(KeyCode::Key3) { self.selected = 2; return true; }
        if is_key_pressed(KeyCode::Key4) { self.selected = 3; return true; }
        if is_key_pressed(KeyCode::Key5) { self.selected = 4; return true; }
        if is_key_pressed(KeyCode::Key6) { self.selected = 5; return true; }
        if is_key_pressed(KeyCode::Key7) { self.selected = 6; return true; }
        if is_key_pressed(KeyCode::Key8) { self.selected = 7; return true; }
        if is_key_pressed(KeyCode::Key9) { self.selected = 8; return true; }

        let (size, start_x, y) = Self::layout(sw, sh);

        if is_mouse_button_pressed(MouseButton::Left) {
            let (mx, my) = mouse_position();
            for i in 0..9 {
                let x = start_x + i as f32 * (size + 4.0);
                if mx >= x && mx <= x + size && my >= y && my <= y + size {
                    self.selected = i;
                    return true;
                }
            }
        }

        for t in touches() {
            if t.phase == TouchPhase::Started {
                for i in 0..9 {
                    let x = start_x + i as f32 * (size + 4.0);
                    if t.position.x >= x
                        && t.position.x <= x + size
                        && t.position.y >= y
                        && t.position.y <= y + size
                    {
                        self.selected = i;
                        return true;
                    }
                }
            }
        }
        false
    }

    fn layout(sw: f32, sh: f32) -> (f32, f32, f32) {
        let size = (sw / 14.0).clamp(34.0, 50.0);
        let gap = 4.0;
        let total = 9.0 * size + 8.0 * gap;
        let start_x = (sw - total) / 2.0;
        let y = sh - size - 10.0;
        (size, start_x, y)
    }

    fn draw(&self, sw: f32, sh: f32) {
        let (size, start_x, y) = Self::layout(sw, sh);
        for (i, block) in self.slots.iter().enumerate() {
            let x = start_x + i as f32 * (size + 4.0);
            let bg = if i == self.selected {
                Color::new(0.90, 0.85, 0.40, 0.90)
            } else {
                Color::new(0.15, 0.15, 0.20, 0.75)
            };
            draw_rectangle(x, y, size, size, bg);
            draw_rectangle_lines(x, y, size, size, 2.0, WHITE);
            let inner = size * 0.55;
            draw_rectangle(
                x + (size - inner) / 2.0,
                y + (size - inner) / 2.0,
                inner,
                inner,
                block.color(),
            );
            draw_text(&format!("{}", i + 1), x + 3.0, y + 14.0, 12.0, WHITE);
        }
    }
}

// ==================== MESH & RENDERER ====================
struct ChunkMesh {
    mesh: Mesh,
}

impl ChunkMesh {
    fn build(chunk: &Chunk, world: &World) -> Self {
        let mut vertices: Vec<Vertex> = Vec::new();
        let mut indices: Vec<u16> = Vec::new();

        for x in 0..CHUNK_SIZE {
            for y in 0..CHUNK_HEIGHT {
                for z in 0..CHUNK_SIZE {
                    let block = chunk.get(x, y, z);
                    if block == BlockType::Air {
                        continue;
                    }

                    let wx = chunk.cx * CHUNK_SIZE as i32 + x as i32;
                    let wy = y as i32;
                    let wz = chunk.cz * CHUNK_SIZE as i32 + z as i32;
                    let color = block.color();

                    if block.is_liquid() {
                        if world.get_block(wx + 1, wy, wz) == BlockType::Air {
                            add_face(&mut vertices, &mut indices, x, y, z, Face::Right, color);
                        }
                        if world.get_block(wx - 1, wy, wz) == BlockType::Air {
                            add_face(&mut vertices, &mut indices, x, y, z, Face::Left, color);
                        }
                        if world.get_block(wx, wy + 1, wz) == BlockType::Air {
                            add_face(&mut vertices, &mut indices, x, y, z, Face::Top, color);
                        }
                        if world.get_block(wx, wy, wz + 1) == BlockType::Air {
                            add_face(&mut vertices, &mut indices, x, y, z, Face::Front, color);
                        }
                        if world.get_block(wx, wy, wz - 1) == BlockType::Air {
                            add_face(&mut vertices, &mut indices, x, y, z, Face::Back, color);
                        }
                        continue;
                    }

                    if !world.get_block(wx + 1, wy, wz).is_solid() {
                        add_face(&mut vertices, &mut indices, x, y, z, Face::Right, color);
                    }
                    if !world.get_block(wx - 1, wy, wz).is_solid() {
                        add_face(&mut vertices, &mut indices, x, y, z, Face::Left, color);
                    }
                    if !world.get_block(wx, wy + 1, wz).is_solid() {
                        add_face(&mut vertices, &mut indices, x, y, z, Face::Top, color);
                    }
                    if !world.get_block(wx, wy - 1, wz).is_solid() {
                        add_face(&mut vertices, &mut indices, x, y, z, Face::Bottom, color);
                    }
                    if !world.get_block(wx, wy, wz + 1).is_solid() {
                        add_face(&mut vertices, &mut indices, x, y, z, Face::Front, color);
                    }
                    if !world.get_block(wx, wy, wz - 1).is_solid() {
                        add_face(&mut vertices, &mut indices, x, y, z, Face::Back, color);
                    }
                }
            }
        }

        ChunkMesh {
            mesh: Mesh {
                vertices,
                indices,
                texture: None,
            },
        }
    }
}

#[derive(Clone, Copy)]
enum Face {
    Right,
    Left,
    Top,
    Bottom,
    Front,
    Back,
}

fn add_face(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    x: usize,
    y: usize,
    z: usize,
    face: Face,
    color: Color,
) {
    let base = vertices.len() as u16;
    let fx = x as f32;
    let fy = y as f32;
    let fz = z as f32;

    let (p0, p1, p2, p3, normal) = match face {
        Face::Right => (
            vec3(fx + 1.0, fy, fz),
            vec3(fx + 1.0, fy + 1.0, fz),
            vec3(fx + 1.0, fy + 1.0, fz + 1.0),
            vec3(fx + 1.0, fy, fz + 1.0),
            Vec4::new(1.0, 0.0, 0.0, 0.0),
        ),
        Face::Left => (
            vec3(fx, fy, fz + 1.0),
            vec3(fx, fy + 1.0, fz + 1.0),
            vec3(fx, fy + 1.0, fz),
            vec3(fx, fy, fz),
            Vec4::new(-1.0, 0.0, 0.0, 0.0),
        ),
        Face::Top => (
            vec3(fx, fy + 1.0, fz),
            vec3(fx, fy + 1.0, fz + 1.0),
            vec3(fx + 1.0, fy + 1.0, fz + 1.0),
            vec3(fx + 1.0, fy + 1.0, fz),
            Vec4::new(0.0, 1.0, 0.0, 0.0),
        ),
        Face::Bottom => (
            vec3(fx, fy, fz),
            vec3(fx + 1.0, fy, fz),
            vec3(fx + 1.0, fy, fz + 1.0),
            vec3(fx, fy, fz + 1.0),
            Vec4::new(0.0, -1.0, 0.0, 0.0),
        ),
        Face::Front => (
            vec3(fx, fy, fz + 1.0),
            vec3(fx + 1.0, fy, fz + 1.0),
            vec3(fx + 1.0, fy + 1.0, fz + 1.0),
            vec3(fx, fy + 1.0, fz + 1.0),
            Vec4::new(0.0, 0.0, 1.0, 0.0),
        ),
        Face::Back => (
            vec3(fx + 1.0, fy, fz),
            vec3(fx, fy, fz),
            vec3(fx, fy + 1.0, fz),
            vec3(fx + 1.0, fy + 1.0, fz),
            Vec4::new(0.0, 0.0, -1.0, 0.0),
        ),
    };

    let c = [
        (color.r * 255.0) as u8,
        (color.g * 255.0) as u8,
        (color.b * 255.0) as u8,
        (color.a * 255.0) as u8,
    ];

    for p in [p0, p1, p2, p3] {
        vertices.push(Vertex {
            position: p,
            uv: Vec2::ZERO,
            color: c,
            normal,
        });
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

struct ChunkRenderer {
    meshes: HashMap<(i32, i32), ChunkMesh>,
}

impl ChunkRenderer {
    fn new() -> Self {
        Self {
            meshes: HashMap::new(),
        }
    }

    fn ensure(&mut self, cx: i32, cz: i32, world: &World) {
        if !self.meshes.contains_key(&(cx, cz)) {
            if let Some(chunk) = world.get_chunk(cx, cz) {
                self.meshes.insert((cx, cz), ChunkMesh::build(chunk, world));
            }
        }
    }

    fn draw(&self) {
        for m in self.meshes.values() {
            if !m.mesh.vertices.is_empty() {
                draw_mesh(&m.mesh);
            }
        }
    }

    fn invalidate(&mut self, cx: i32, cz: i32) {
        for dx in -1..=1 {
            for dz in -1..=1 {
                self.meshes.remove(&(cx + dx, cz + dz));
            }
        }
    }

    fn clear(&mut self) {
        self.meshes.clear();
    }
}

// ==================== TOUCH CONTROLS ====================
struct TouchState {
    move_vec: Vec2,
    look_vec: Vec2,
    break_pressed: bool,
    place_pressed: bool,
    jump_pressed: bool,
    back_pressed: bool,
}

struct TouchControls {
    joystick_active: bool,
    joystick_center: Vec2,
    joystick_pos: Vec2,
    look_last: Option<Vec2>,
}

impl TouchControls {
    fn new() -> Self {
        Self {
            joystick_active: false,
            joystick_center: Vec2::ZERO,
            joystick_pos: Vec2::ZERO,
            look_last: None,
        }
    }

    fn update(&mut self) -> TouchState {
        let mut state = TouchState {
            move_vec: Vec2::ZERO,
            look_vec: Vec2::ZERO,
            break_pressed: false,
            place_pressed: false,
            jump_pressed: false,
            back_pressed: false,
        };

        let sw = screen_width();
        let sh = screen_height();
        let touches_list = touches();
        let mut joystick_active = false;
        let mut new_look_last: Option<Vec2> = None;

        for touch in touches_list {
            let pos = touch.position;

            let in_hotbar = pos.y > sh - 68.0 && pos.x > sw * 0.12 && pos.x < sw * 0.88;
            if in_hotbar {
                continue;
            }

            if pos.x < sw * 0.42 && pos.y > sh * 0.45 {
                joystick_active = true;
                if !self.joystick_active {
                    self.joystick_center = pos;
                }
                self.joystick_pos = pos;
                let d = pos - self.joystick_center;
                let len = d.length();
                if len > 5.0 {
                    state.move_vec = d / len * (len / 85.0).min(1.0);
                }
            }

            if pos.x > sw * 0.42 && pos.y < sh * 0.68 {
                if let Some(last) = self.look_last {
                    let delta = pos - last;
                    state.look_vec += vec2(delta.x, -delta.y) * 0.012;
                }
                new_look_last = Some(pos);
            }

            if touch.phase == TouchPhase::Started {
                if pos.x > sw * 0.78 && pos.y > sh * 0.68 {
                    state.break_pressed = true;
                }
                if pos.x > sw * 0.56 && pos.x <= sw * 0.78 && pos.y > sh * 0.68 {
                    state.place_pressed = true;
                }
                if pos.x > sw * 0.56
                    && pos.x <= sw * 0.78
                    && pos.y > sh * 0.48
                    && pos.y <= sh * 0.68
                {
                    state.jump_pressed = true;
                }
                if pos.x < 95.0 && pos.y < 55.0 {
                    state.back_pressed = true;
                }
            }
        }

        self.joystick_active = joystick_active;
        self.look_last = new_look_last;
        state
    }

    fn draw(&self, sw: f32, sh: f32) {
        let (jcx, jcy) = if self.joystick_active {
            (self.joystick_center.x, self.joystick_center.y)
        } else {
            (110.0, sh - 110.0)
        };
        draw_circle(jcx, jcy, 58.0, Color::new(0.35, 0.35, 0.45, 0.35));
        draw_circle_lines(jcx, jcy, 58.0, 2.0, Color::new(1.0, 1.0, 1.0, 0.5));
        if self.joystick_active {
            draw_circle(
                self.joystick_pos.x,
                self.joystick_pos.y,
                26.0,
                Color::new(0.88, 0.88, 0.98, 0.80),
            );
        } else {
            draw_circle(jcx, jcy, 26.0, Color::new(0.72, 0.72, 0.80, 0.60));
        }

        draw_circle(sw - 76.0, sh - 76.0, 42.0, Color::new(0.82, 0.22, 0.22, 0.82));
        draw_circle_lines(sw - 76.0, sh - 76.0, 42.0, 2.0, WHITE);
        draw_text("BREAK", sw - 112.0, sh - 71.0, 15.0, WHITE);

        draw_circle(sw - 176.0, sh - 76.0, 42.0, Color::new(0.22, 0.78, 0.28, 0.82));
        draw_circle_lines(sw - 176.0, sh - 76.0, 42.0, 2.0, WHITE);
        draw_text("PLACE", sw - 212.0, sh - 71.0, 15.0, WHITE);

        draw_circle(sw - 176.0, sh - 172.0, 36.0, Color::new(0.25, 0.55, 0.90, 0.80));
        draw_circle_lines(sw - 176.0, sh - 172.0, 36.0, 2.0, WHITE);
        draw_text("JUMP", sw - 204.0, sh - 167.0, 14.0, WHITE);

        draw_rectangle(10.0, 10.0, 78.0, 38.0, Color::new(0.28, 0.28, 0.38, 0.80));
        draw_rectangle_lines(10.0, 10.0, 78.0, 38.0, 2.0, WHITE);
        draw_text("MENU", 22.0, 35.0, 17.0, WHITE);
    }
}

// ==================== STORAGE ====================
#[derive(Serialize, Deserialize)]
struct SaveData {
    seed: u32,
    chunks: Vec<Chunk>,
    pos: (f32, f32, f32),
    yaw: f32,
    pitch: f32,
}

fn save_dir() -> PathBuf {
    let mut p = if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home)
    } else if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata)
    } else if let Ok(profile) = std::env::var("USERPROFILE") {
        PathBuf::from(profile)
    } else {
        PathBuf::from(".")
    };
    p.push(SAVE_DIR);
    let _ = fs::create_dir_all(&p);
    p
}

fn save_world(world: &World, player: &Player, filename: &str) -> std::io::Result<()> {
    let data = SaveData {
        seed: world.seed,
        chunks: world.chunks.values().cloned().collect(),
        pos: (player.pos.x, player.pos.y, player.pos.z),
        yaw: player.yaw,
        pitch: player.pitch,
    };
    let bytes = bincode::serialize(&data)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
    fs::write(save_dir().join(filename), bytes)
}

fn load_world(filename: &str) -> Option<(World, Player)> {
    let bytes = fs::read(save_dir().join(filename)).ok()?;
    let data: SaveData = bincode::deserialize(&bytes).ok()?;
    let mut world = World::new(data.seed, 4);
    for chunk in data.chunks {
        world.chunks.insert((chunk.cx, chunk.cz), chunk);
    }
    let mut player = Player::new();
    player.pos = vec3(data.pos.0, data.pos.1, data.pos.2);
    player.yaw = data.yaw;
    player.pitch = data.pitch;
    Some((world, player))
}

// ==================== LAUNCHER DATA ====================
#[derive(Clone)]
struct MapInfo {
    title: &'static str,
    tag: &'static str,
    seed: u32,
}

fn available_maps() -> Vec<MapInfo> {
    vec![
        MapInfo { title: "Legacy Console Hills", tag: "FREE WORLD", seed: 303 },
        MapInfo { title: "Fun Week Arena", tag: "FREE MINIGAME", seed: 101 },
        MapInfo { title: "Sky Glide Course", tag: "FREE MINIGAME", seed: 202 },
        MapInfo { title: "Infinite Plains", tag: "FREE WORLD", seed: 505 },
    ]
}

#[derive(Clone)]
struct LauncherData {
    username: String,
    map_index: usize,
    low_spec: bool,
}

impl LauncherData {
    fn load() -> Self {
        let mut d = Self {
            username: "LegacyPlayer".to_string(),
            map_index: 0,
            low_spec: false,
        };
        if let Ok(content) = fs::read_to_string(save_dir().join("profile.txt")) {
            for line in content.lines() {
                if let Some(v) = line.strip_prefix("username=") {
                    d.username = v.trim().to_string();
                } else if let Some(v) = line.strip_prefix("map=") {
                    d.map_index = v.trim().parse().unwrap_or(0);
                } else if let Some(v) = line.strip_prefix("low_spec=") {
                    d.low_spec = v.trim() == "true";
                }
            }
        }
        d
    }

    fn save(&self) {
        let content = format!(
            "username={}\nmap={}\nlow_spec={}\n",
            self.username, self.map_index, self.low_spec
        );
        let _ = fs::write(save_dir().join("profile.txt"), content);
    }
}

// ==================== UI HELPERS ====================
fn in_rect(px: f32, py: f32, rx: f32, ry: f32, rw: f32, rh: f32) -> bool {
    px >= rx && px <= rx + rw && py >= ry && py <= ry + rh
}

fn button(x: f32, y: f32, w: f32, h: f32, label: &str, active: bool) -> bool {
    let (mx, my) = mouse_position();
    let hover = in_rect(mx, my, x, y, w, h);
    let clicked = is_mouse_button_pressed(MouseButton::Left) && hover;
    let bg = if active {
        Color::new(0.28, 0.62, 0.32, 1.0)
    } else if hover {
        Color::new(0.36, 0.40, 0.48, 1.0)
    } else {
        Color::new(0.20, 0.23, 0.30, 1.0)
    };
    draw_rectangle(x, y, w, h, bg);
    draw_rectangle_lines(x, y, w, h, 2.0, WHITE);
    draw_text(label, x + 14.0, y + h * 0.65, 20.0, WHITE);
    clicked
}

fn sky_color(t: f32) -> Color {
    if t < 0.45 {
        Color::new(0.53, 0.81, 0.92, 1.0)
    } else if t < 0.55 {
        Color::new(1.0, 0.55, 0.24, 1.0)
    } else if t < 0.65 {
        Color::new(0.40, 0.25, 0.35, 1.0)
    } else {
        Color::new(0.04, 0.05, 0.12, 1.0)
    }
}

// ==================== APP SCREEN ====================
#[derive(PartialEq, Eq)]
enum AppScreen {
    Launcher,
    AccountModal,
    Loading,
    InGame,
}

fn window_conf() -> Conf {
    Conf {
        window_title: "Legacy Craft RS".to_owned(),
        window_width: 1280,
        window_height: 720,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut data = LauncherData::load();
    let maps = available_maps();
    let mut screen = AppScreen::Launcher;
    let mut name_buf = data.username.clone();

    let mut world: Option<World> = None;
    let mut player = Player::new();
    let mut renderer = ChunkRenderer::new();
    let mut inventory = Inventory::new();
    let mut touch = TouchControls::new();
    let mut look_active = false;

    let mut loading_progress = 0.0f32;
    let mut loading_target_rd = 4;
    let mut loading_seed = 303u32;

    loop {
        let dt = get_frame_time();
        let sw = screen_width();
        let sh = screen_height();

        match screen {
            AppScreen::Launcher => {
                clear_background(Color::new(0.09, 0.11, 0.15, 1.0));
                draw_rectangle(0.0, 0.0, sw, 64.0, Color::new(0.14, 0.16, 0.22, 1.0));
                draw_line(0.0, 64.0, sw, 64.0, 2.0, GOLD);
                draw_text("LEGACY CRAFT RS", 24.0, 42.0, 26.0, WHITE);

                let aw = 210.0;
                let ax = sw - aw - 20.0;
                if button(
                    ax,
                    12.0,
                    aw,
                    40.0,
                    &format!("Offline: {}", data.username),
                    false,
                ) {
                    name_buf = data.username.clone();
                    screen = AppScreen::AccountModal;
                }

                let px = 28.0;
                let py = 86.0;
                let pw = (sw * 0.48).max(320.0);
                let ph = (sh - 195.0).max(200.0);
                draw_rectangle(px, py, pw, ph, Color::new(0.13, 0.15, 0.20, 1.0));
                draw_rectangle_lines(px, py, pw, ph, 2.0, LIGHTGRAY);
                draw_text("SELECT WORLD", px + 16.0, py + 30.0, 20.0, GOLD);

                let mut my = py + 50.0;
                for (i, m) in maps.iter().enumerate() {
                    let label = format!("{}  [{}]", m.title, m.tag);
                    if button(px + 16.0, my, pw - 32.0, 52.0, &label, i == data.map_index) {
                        data.map_index = i;
                        data.save();
                    }
                    my += 60.0;
                }

                if button(px, sh - 84.0, 190.0, 52.0, "PLAY", true) {
                    let map = &maps[data.map_index];
                    loading_seed = map.seed;
                    loading_target_rd = if data.low_spec { 2 } else { 4 };
                    loading_progress = 0.0;
                    screen = AppScreen::Loading;
                }

                let low_label = if data.low_spec {
                    "Low Spec: ON"
                } else {
                    "Low Spec: OFF"
                };
                if button(px + 205.0, sh - 84.0, 200.0, 52.0, low_label, false) {
                    data.low_spec = !data.low_spec;
                    data.save();
                }

                if button(px + 420.0, sh - 84.0, 200.0, 52.0, "LOAD SAVE", false) {
                    if let Some((w, p)) = load_world("world.bin") {
                        world = Some(w);
                        player = p;
                        renderer = ChunkRenderer::new();
                        inventory = Inventory::new();
                        screen = AppScreen::InGame;
                    }
                }

                draw_text(
                    "Version v0.4.0  •  Offline Account  •  Legacy Console Inspired",
                    16.0,
                    sh - 16.0,
                    15.0,
                    GRAY,
                );
            }

            AppScreen::AccountModal => {
                clear_background(Color::new(0.09, 0.11, 0.15, 1.0));
                draw_text("OFFLINE ACCOUNT", 40.0, 80.0, 28.0, WHITE);
                draw_text(
                    "Enter username (saved locally, no online auth):",
                    40.0,
                    130.0,
                    20.0,
                    LIGHTGRAY,
                );
                draw_rectangle(40.0, 150.0, 340.0, 44.0, Color::new(0.20, 0.22, 0.28, 1.0));
                draw_rectangle_lines(40.0, 150.0, 340.0, 44.0, 2.0, WHITE);
                draw_text(&name_buf, 52.0, 180.0, 22.0, WHITE);

                while let Some(c) = get_char_pressed() {
                    if (c.is_ascii_alphanumeric() || c == '_') && name_buf.len() < 16 {
                        name_buf.push(c);
                    }
                }
                if is_key_pressed(KeyCode::Backspace) {
                    name_buf.pop();
                }

                if button(40.0, 220.0, 140.0, 44.0, "SAVE", true) {
                    if !name_buf.is_empty() {
                        data.username = name_buf.clone();
                        data.save();
                    }
                    screen = AppScreen::Launcher;
                }
                if button(200.0, 220.0, 140.0, 44.0, "CANCEL", false) {
                    screen = AppScreen::Launcher;
                }
            }

            AppScreen::Loading => {
                clear_background(Color::new(0.08, 0.10, 0.14, 1.0));
                draw_text("LOADING WORLD...", 40.0, sh * 0.40, 30.0, WHITE);
                loading_progress += dt * 1.8;

                let bar_w = (sw * 0.6).min(520.0);
                let bar_x = (sw - bar_w) / 2.0;
                let bar_y = sh * 0.50;
                draw_rectangle(bar_x, bar_y, bar_w, 28.0, Color::new(0.18, 0.20, 0.26, 1.0));
                draw_rectangle_lines(bar_x, bar_y, bar_w, 28.0, 2.0, WHITE);

                let pct = loading_progress.min(1.0);
                draw_rectangle(
                    bar_x + 2.0,
                    bar_y + 2.0,
                    (bar_w - 4.0) * pct,
                    24.0,
                    Color::new(0.28, 0.68, 0.34, 1.0),
                );
                draw_text(
                    &format!("Generating chunks... {}%", (pct * 100.0) as i32),
                    bar_x,
                    bar_y + 54.0,
                    20.0,
                    LIGHTGRAY,
                );

                if loading_progress >= 1.0 {
                    let mut w = World::new(loading_seed, loading_target_rd);
                    let pcx = (8.0 / CHUNK_SIZE as f32).floor() as i32;
                    let pcz = (8.0 / CHUNK_SIZE as f32).floor() as i32;
                    for dx in -loading_target_rd..=loading_target_rd {
                        for dz in -loading_target_rd..=loading_target_rd {
                            w.load_chunk(pcx + dx, pcz + dz);
                        }
                    }
                    let mut p = Player::new();
                    p.pos.y = w.get_surface_y(8, 8) + 1.0;

                    world = Some(w);
                    player = p;
                    renderer = ChunkRenderer::new();
                    inventory = Inventory::new();
                    touch = TouchControls::new();
                    look_active = false;
                    screen = AppScreen::InGame;
                }
            }

            AppScreen::InGame => {
                let touch_state = touch.update();
                let _ = inventory.handle_hotbar_input(sw, sh);

                if touch_state.back_pressed || is_key_pressed(KeyCode::Escape) {
                    if let Some(w) = &world {
                        let _ = save_world(w, &player, "world.bin");
                    }
                    look_active = false;
                    screen = AppScreen::Launcher;
                    continue;
                }

                if is_key_pressed(KeyCode::F5) {
                    if let Some(w) = &world {
                        let _ = save_world(w, &player, "world.bin");
                    }
                }
                if is_key_pressed(KeyCode::F9) {
                    if let Some((w, p)) = load_world("world.bin") {
                        world = Some(w);
                        player = p;
                        renderer.clear();
                    }
                }

                let mouse_delta = if look_active {
                    mouse_delta_position()
                } else {
                    Vec2::ZERO
                };
                if is_key_pressed(KeyCode::Tab) {
                    look_active = !look_active;
                }

                let w = world.as_mut().unwrap();

                player.update(
                    dt,
                    w,
                    touch_state.move_vec,
                    touch_state.look_vec,
                    mouse_delta,
                    touch_state.jump_pressed,
                );
                w.update_chunks_around(player.pos.x, player.pos.z);

                let mouse_break = is_mouse_button_pressed(MouseButton::Left) && look_active;
                let mouse_place = is_mouse_button_pressed(MouseButton::Right) && look_active;

                if mouse_break || touch_state.break_pressed {
                    if let Some((cx, cz)) = player.try_break(w) {
                        renderer.invalidate(cx, cz);
                    }
                }
                if mouse_place || touch_state.place_pressed {
                    if let Some((cx, cz)) = player.try_place(w, inventory.selected_block()) {
                        renderer.invalidate(cx, cz);
                    }
                }

                let pcx = (player.pos.x / CHUNK_SIZE as f32).floor() as i32;
                let pcz = (player.pos.z / CHUNK_SIZE as f32).floor() as i32;
                let rd = w.render_distance;
                for dx in -rd..=rd {
                    for dz in -rd..=rd {
                        renderer.ensure(pcx + dx, pcz + dz, w);
                    }
                }

                let cam_pos = player.pos + vec3(0.0, 1.62, 0.0);
                let target = cam_pos + player.forward();
                set_camera(&Camera3D {
                    position: cam_pos,
                    target,
                    up: vec3(0.0, 1.0, 0.0),
                    fovy: 70.0,
                    ..Default::default()
                });

                let t = (get_time() as f32 * 0.04) % 1.0;
                clear_background(sky_color(t));

                renderer.draw();
                w.draw_entities();

                set_default_camera();

                draw_line(sw / 2.0 - 10.0, sh / 2.0, sw / 2.0 + 10.0, sh / 2.0, 2.0, WHITE);
                draw_line(sw / 2.0, sh / 2.0 - 10.0, sw / 2.0, sh / 2.0 + 10.0, 2.0, WHITE);

                draw_text(
                    &format!(
                        "Pos: {:.1}, {:.1}, {:.1}  |  Chunks: {}  |  FPS: {}",
                        player.pos.x,
                        player.pos.y,
                        player.pos.z,
                        w.chunks.len(),
                        get_fps()
                    ),
                    10.0,
                    26.0,
                    18.0,
                    WHITE,
                );
                draw_text(
                    "WASD:Move  Space:Jump  Tab:MouseLook  LMB:Break  RMB:Place  1-9:Block  F5:Save  F9:Load",
                    10.0,
                    sh - 68.0,
                    15.0,
                    LIGHTGRAY,
                );

                inventory.draw(sw, sh);
                touch.draw(sw, sh);
            }
        }

        next_frame().await;
    }
}
