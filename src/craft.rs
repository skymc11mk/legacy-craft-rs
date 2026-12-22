// Legacy Craft - voxel engine, stage 1
// chunked world, face-culled meshes, physics, touch controls, mine/build.
// Original code. No Mojang/Microsoft code or assets.
use macroquad::prelude::*;

const W: usize = 96;
const D: usize = 96;
const H: usize = 40;
const CS: usize = 16;
const NC: usize = W / CS;
const SEA: usize = 11;
const MAX_QUADS: usize = 700; // keeps every mesh under macroquad's draw-call limits

// ------------------------------------------------------------ noise
fn hash2(x: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(374761393)
        .wrapping_add((z as u32).wrapping_mul(668265263))
        .wrapping_add(seed.wrapping_mul(2246822519));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    (h & 0xffff) as f32 / 65535.0
}

fn vnoise(x: f32, z: f32, seed: u32) -> f32 {
    let xi = x.floor();
    let zi = z.floor();
    let fx = x - xi;
    let fz = z - zi;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sz = fz * fz * (3.0 - 2.0 * fz);
    let (ix, iz) = (xi as i32, zi as i32);
    let a = hash2(ix, iz, seed);
    let b = hash2(ix + 1, iz, seed);
    let c = hash2(ix, iz + 1, seed);
    let d = hash2(ix + 1, iz + 1, seed);
    let top = a + (b - a) * sx;
    let bot = c + (d - c) * sx;
    top + (bot - top) * sz
}

fn fbm(x: f32, z: f32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for i in 0..4u32 {
        sum += amp * vnoise(x * freq, z * freq, seed.wrapping_add(i * 131));
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

// ------------------------------------------------------------ blocks
// 0 air, 1 grass, 2 dirt, 3 stone, 4 sand, 5 wood, 6 leaves, 7 planks
fn block_color(t: u8, face: usize) -> Color {
    match t {
        1 => {
            if face == 2 {
                Color::new(0.30, 0.65, 0.22, 1.0)
            } else if face == 3 {
                Color::new(0.45, 0.32, 0.20, 1.0)
            } else {
                Color::new(0.38, 0.50, 0.22, 1.0)
            }
        }
        2 => Color::new(0.45, 0.32, 0.20, 1.0),
        3 => Color::new(0.52, 0.52, 0.54, 1.0),
        4 => Color::new(0.86, 0.80, 0.55, 1.0),
        5 => Color::new(0.40, 0.28, 0.14, 1.0),
        6 => Color::new(0.18, 0.50, 0.16, 1.0),
        _ => Color::new(0.70, 0.55, 0.32, 1.0),
    }
}

// neighbour offset, quad corners, shade
const FACES: [([i32; 3], [[f32; 3]; 4], f32); 6] = [
    ([1, 0, 0], [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0, 1.0]], 0.80),
    ([-1, 0, 0], [[0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0]], 0.80),
    ([0, 1, 0], [[0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0]], 1.00),
    ([0, -1, 0], [[0.0, 0.0, 1.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0]], 0.50),
    ([0, 0, 1], [[1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0], [0.0, 0.0, 1.0]], 0.65),
    ([0, 0, -1], [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [1.0, 0.0, 0.0]], 0.65),
];

// ------------------------------------------------------------ world
struct World {
    b: Vec<u8>,
    seed: u32,
    meshes: Vec<Vec<Mesh>>,
    dirty: Vec<bool>,
}

impl World {
    fn new(seed: u32) -> World {
        let mut meshes: Vec<Vec<Mesh>> = Vec::new();
        for _ in 0..(NC * NC) {
            meshes.push(Vec::new());
        }
        World {
            b: vec![0u8; W * D * H],
            seed,
            meshes,
            dirty: vec![false; NC * NC],
        }
    }

    fn idx(&self, x: usize, y: usize, z: usize) -> usize {
        (y * D + z) * W + x
    }

    fn inside(x: i32, y: i32, z: i32) -> bool {
        x >= 0 && z >= 0 && y >= 0 && (x as usize) < W && (z as usize) < D && (y as usize) < H
    }

    fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        if !World::inside(x, y, z) {
            return 0;
        }
        self.b[self.idx(x as usize, y as usize, z as usize)]
    }

    fn solid(&self, x: i32, y: i32, z: i32) -> bool {
        if y < 0 {
            return true;
        }
        if x < 0 || z < 0 || (x as usize) >= W || (z as usize) >= D {
            return true;
        }
        if (y as usize) >= H {
            return false;
        }
        self.b[self.idx(x as usize, y as usize, z as usize)] != 0
    }

    fn set(&mut self, x: i32, y: i32, z: i32, v: u8) -> bool {
        if !World::inside(x, y, z) {
            return false;
        }
        let i = self.idx(x as usize, y as usize, z as usize);
        self.b[i] = v;
        self.mark(x, z);
        true
    }

    fn mark(&mut self, x: i32, z: i32) {
        let cx = (x.max(0) as usize / CS).min(NC - 1);
        let cz = (z.max(0) as usize / CS).min(NC - 1);
        self.dirty[cz * NC + cx] = true;
        let lx = (x.max(0) as usize) % CS;
        let lz = (z.max(0) as usize) % CS;
        if lx == 0 && cx > 0 {
            self.dirty[cz * NC + cx - 1] = true;
        }
        if lx == CS - 1 && cx + 1 < NC {
            self.dirty[cz * NC + cx + 1] = true;
        }
        if lz == 0 && cz > 0 {
            self.dirty[(cz - 1) * NC + cx] = true;
        }
        if lz == CS - 1 && cz + 1 < NC {
            self.dirty[(cz + 1) * NC + cx] = true;
        }
    }

    fn generate(&mut self) {
        for x in 0..W {
            for z in 0..D {
                let n = fbm(x as f32 / 32.0, z as f32 / 32.0, self.seed);
                let mut h = (6.0 + n * 22.0) as usize;
                if h > H - 8 {
                    h = H - 8;
                }
                for y in 0..=h {
                    let t: u8 = if y == h {
                        if h <= SEA {
                            4
                        } else {
                            1
                        }
                    } else if y + 4 > h {
                        if h <= SEA {
                            4
                        } else {
                            2
                        }
                    } else {
                        3
                    };
                    let i = self.idx(x, y, z);
                    self.b[i] = t;
                }
            }
        }
        // trees
        for x in 3..(W - 3) {
            for z in 3..(D - 3) {
                if hash2(x as i32, z as i32, self.seed ^ 77) >= 0.012 {
                    continue;
                }
                let mut top: i32 = -1;
                for y in (0..H).rev() {
                    if self.b[self.idx(x, y, z)] != 0 {
                        top = y as i32;
                        break;
                    }
                }
                if top < 0 || self.get(x as i32, top, z as i32) != 1 {
                    continue;
                }
                let (xi, zi) = (x as i32, z as i32);
                for i in 1..=4 {
                    self.set(xi, top + i, zi, 5);
                }
                for dx in -2..=2i32 {
                    for dz in -2..=2i32 {
                        for dy in 3..=5i32 {
                            if dx * dx + dz * dz <= 5
                                && !(dx == 0 && dz == 0 && dy <= 4)
                                && self.get(xi + dx, top + dy, zi + dz) == 0
                            {
                                self.set(xi + dx, top + dy, zi + dz, 6);
                            }
                        }
                    }
                }
            }
        }
    }

    fn build_chunk(&self, cx: usize, cz: usize) -> Vec<Mesh> {
        let mut out: Vec<Mesh> = Vec::new();
        let mut verts: Vec<Vertex> = Vec::new();
        let mut inds: Vec<u16> = Vec::new();
        for lz in 0..CS {
            for lx in 0..CS {
                for y in 0..H {
                    let x = cx * CS + lx;
                    let z = cz * CS + lz;
                    let t = self.b[self.idx(x, y, z)];
                    if t == 0 {
                        continue;
                    }
                    for (fi, f) in FACES.iter().enumerate() {
                        let n = f.0;
                        if self.get(x as i32 + n[0], y as i32 + n[1], z as i32 + n[2]) != 0 {
                            continue;
                        }
                        let base = verts.len() as u16;
                        let c0 = block_color(t, fi);
                        let s = f.2;
                        let c = Color::new(c0.r * s, c0.g * s, c0.b * s, 1.0);
                        for q in f.1.iter() {
                            verts.push(Vertex::new(
                                x as f32 + q[0],
                                y as f32 + q[1],
                                z as f32 + q[2],
                                0.0,
                                0.0,
                                c,
                            ));
                        }
                        inds.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                        if verts.len() >= MAX_QUADS * 4 {
                            out.push(Mesh {
                                vertices: std::mem::take(&mut verts),
                                indices: std::mem::take(&mut inds),
                                texture: None,
                            });
                        }
                    }
                }
            }
        }
        if !verts.is_empty() {
            out.push(Mesh {
                vertices: verts,
                indices: inds,
                texture: None,
            });
        }
        out
    }

    fn rebuild_dirty(&mut self, max: usize) {
        let mut done = 0;
        for i in 0..(NC * NC) {
            if self.dirty[i] && done < max {
                let m = self.build_chunk(i % NC, i / NC);
                self.meshes[i] = m;
                self.dirty[i] = false;
                done += 1;
            }
        }
    }

    fn raycast(&self, eye: Vec3, dir: Vec3) -> Option<((i32, i32, i32), (i32, i32, i32))> {
        let mut prev = (
            eye.x.floor() as i32,
            eye.y.floor() as i32,
            eye.z.floor() as i32,
        );
        let mut t = 0.0f32;
        while t < 6.0 {
            let p = eye + dir * t;
            let c = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
            if c != prev {
                if self.get(c.0, c.1, c.2) != 0 {
                    return Some((c, prev));
                }
                prev = c;
            }
            t += 0.04;
        }
        None
    }
}

// ------------------------------------------------------------ player
struct Player {
    pos: Vec3,
    vel_y: f32,
    yaw: f32,
    pitch: f32,
    on_ground: bool,
}

fn collides(w: &World, p: Vec3) -> bool {
    let r = 0.3f32;
    let xs = [-r, r];
    let ys = [0.01f32, 0.9, 1.75];
    for dx in xs.iter() {
        for dz in xs.iter() {
            for dy in ys.iter() {
                if w.solid(
                    (p.x + dx).floor() as i32,
                    (p.y + dy).floor() as i32,
                    (p.z + dz).floor() as i32,
                ) {
                    return true;
                }
            }
        }
    }
    false
}

// ------------------------------------------------------------ ui
fn ui_button(r: Rect, label: &str, bg: Color) {
    draw_rectangle(r.x, r.y, r.w, r.h, bg);
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, Color::new(0.0, 0.0, 0.0, 0.5));
    let size = (r.h * 0.34).max(14.0);
    let d = measure_text(label, None, size as u16, 1.0);
    draw_text(
        label,
        r.x + r.w / 2.0 - d.width / 2.0,
        r.y + r.h / 2.0 + size * 0.32,
        size,
        WHITE,
    );
}

// ------------------------------------------------------------ game
pub async fn run() {
    clear_background(Color::new(0.07, 0.08, 0.10, 1.0));
    draw_text("Generating world...", 40.0, 80.0, 36.0, WHITE);
    next_frame().await;

    let seed = ((get_time() * 1000.0) as u64 as u32) ^ 0x9E37_79B9;
    let mut world = World::new(seed);
    world.generate();
    for i in 0..(NC * NC) {
        let m = world.build_chunk(i % NC, i / NC);
        world.meshes[i] = m;
    }

    // spawn at world centre, on the surface
    let (sx, sz) = ((W / 2) as i32, (D / 2) as i32);
    let mut sy = H as i32 - 1;
    while sy > 0 && world.get(sx, sy, sz) == 0 {
        sy -= 1;
    }
    let mut pl = Player {
        pos: vec3(sx as f32 + 0.5, sy as f32 + 1.2, sz as f32 + 0.5),
        vel_y: 0.0,
        yaw: 0.0,
        pitch: -0.2,
        on_ground: false,
    };

    let hotbar: [u8; 7] = [1, 2, 3, 4, 5, 6, 7];
    let mut sel: usize = 0;
    let mut joy_id: Option<u64> = None;
    let mut joy_origin = vec2(0.0, 0.0);
    let mut joy = vec2(0.0, 0.0);
    let mut look_id: Option<u64> = None;
    let mut look_last = vec2(0.0, 0.0);

    loop {
        let dt = get_frame_time().min(0.05);
        let sw = screen_width();
        let sh = screen_height();
        let u = (sw.min(sh) / 400.0).max(0.6);

        let r_jump = Rect::new(sw - 100.0 * u, sh - 110.0 * u, 84.0 * u, 84.0 * u);
        let r_mine = Rect::new(sw - 200.0 * u, sh - 80.0 * u, 84.0 * u, 60.0 * u);
        let r_build = Rect::new(sw - 100.0 * u, sh - 210.0 * u, 84.0 * u, 84.0 * u);
        let r_menu = Rect::new(10.0 * u, 10.0 * u, 70.0 * u, 36.0 * u);
        let slot = 36.0 * u;
        let hb_x = (sw - slot * 7.0) / 2.0;
        let mut jump = false;
        let mut mine = false;
        let mut build = false;
        let mut menu = false;
        let mut key_f = 0.0f32;
        let mut key_r = 0.0f32;

        // ---- touch
        for t in touches() {
            match t.phase {
                TouchPhase::Started => {
                    if r_jump.contains(t.position) {
                        jump = true;
                    } else if r_mine.contains(t.position) {
                        mine = true;
                    } else if r_build.contains(t.position) {
                        build = true;
                    } else if r_menu.contains(t.position) {
                        menu = true;
                    } else if t.position.y < slot + 20.0 * u && t.position.x >= hb_x && t.position.x < hb_x + slot * 7.0 {
                        sel = (((t.position.x - hb_x) / slot) as usize).min(6);
                    } else if t.position.x < sw * 0.45 && joy_id.is_none() {
                        joy_id = Some(t.id);
                        joy_origin = t.position;
                        joy = vec2(0.0, 0.0);
                    } else if look_id.is_none() {
                        look_id = Some(t.id);
                        look_last = t.position;
                    }
                }
                TouchPhase::Ended | TouchPhase::Cancelled => {
                    if joy_id == Some(t.id) {
                        joy_id = None;
                        joy = vec2(0.0, 0.0);
                    }
                    if look_id == Some(t.id) {
                        look_id = None;
                    }
                }
                _ => {
                    if joy_id == Some(t.id) {
                        let mut v = (t.position - joy_origin) / (60.0 * u);
                        if v.length() > 1.0 {
                            v = v.normalize();
                        }
                        if v.length() < 0.15 {
                            v = vec2(0.0, 0.0);
                        }
                        joy = v;
                    }
                    if look_id == Some(t.id) {
                        let d = t.position - look_last;
                        pl.yaw -= d.x * 0.005;
                        pl.pitch -= d.y * 0.005;
                        look_last = t.position;
                    }
                }
            }
        }

        // ---- keyboard (desktop)
        if is_key_down(KeyCode::W) {
            key_f += 1.0;
        }
        if is_key_down(KeyCode::S) {
            key_f -= 1.0;
        }
        if is_key_down(KeyCode::D) {
            key_r += 1.0;
        }
        if is_key_down(KeyCode::A) {
            key_r -= 1.0;
        }
        if is_key_down(KeyCode::Left) {
            pl.yaw += 1.8 * dt;
        }
        if is_key_down(KeyCode::Right) {
            pl.yaw -= 1.8 * dt;
        }
        if is_key_down(KeyCode::Up) {
            pl.pitch += 1.5 * dt;
        }
        if is_key_down(KeyCode::Down) {
            pl.pitch -= 1.5 * dt;
        }
        if is_key_pressed(KeyCode::Space) {
            jump = true;
        }
        if is_key_pressed(KeyCode::Q) {
            mine = true;
        }
        if is_key_pressed(KeyCode::E) {
            build = true;
        }
        if is_key_pressed(KeyCode::R) {
            sel = (sel + 1) % 7;
        }
        if is_key_pressed(KeyCode::Escape) {
            menu = true;
        }
        if menu {
            set_default_camera();
            return;
        }
        pl.pitch = pl.pitch.max(-1.5).min(1.5);

        // ---- movement + physics
        let flat = vec3(pl.yaw.sin(), 0.0, pl.yaw.cos());
        let right = flat.cross(vec3(0.0, 1.0, 0.0)).normalize();
        let mut mv = flat * (-joy.y + key_f) + right * (joy.x + key_r);
        if mv.length() > 1.0 {
            mv = mv.normalize();
        }
        let step = mv * 4.3 * dt;
        let np = vec3(pl.pos.x + step.x, pl.pos.y, pl.pos.z);
        if !collides(&world, np) {
            pl.pos.x = np.x;
        }
        let np = vec3(pl.pos.x, pl.pos.y, pl.pos.z + step.z);
        if !collides(&world, np) {
            pl.pos.z = np.z;
        }
        if jump && pl.on_ground {
            pl.vel_y = 8.0;
        }
        pl.vel_y -= 24.0 * dt;
        if pl.vel_y < -40.0 {
            pl.vel_y = -40.0;
        }
        pl.on_ground = false;
        let ny = pl.pos.y + pl.vel_y * dt;
        let np = vec3(pl.pos.x, ny, pl.pos.z);
        if collides(&world, np) {
            if pl.vel_y < 0.0 {
                pl.on_ground = true;
            }
            pl.vel_y = 0.0;
        } else {
            pl.pos.y = ny;
        }
        if pl.pos.y < -10.0 {
            pl.pos = vec3(sx as f32 + 0.5, H as f32, sz as f32 + 0.5);
            pl.vel_y = 0.0;
        }

        // ---- camera + interaction
        let eye = pl.pos + vec3(0.0, 1.62, 0.0);
        let fwd = vec3(
            pl.yaw.sin() * pl.pitch.cos(),
            pl.pitch.sin(),
            pl.yaw.cos() * pl.pitch.cos(),
        );
        let hit = world.raycast(eye, fwd);
        if mine || build {
            if let Some((h, p)) = hit {
                if mine && h.1 > 0 {
                    world.set(h.0, h.1, h.2, 0);
                } else if build && world.get(p.0, p.1, p.2) == 0 {
                    world.set(p.0, p.1, p.2, hotbar[sel]);
                    if collides(&world, pl.pos) {
                        world.set(p.0, p.1, p.2, 0);
                    }
                }
            }
        }
        world.rebuild_dirty(2);

        // ---- draw 3D
        clear_background(Color::new(0.53, 0.76, 0.93, 1.0));
        set_camera(&Camera3D {
            position: eye,
            target: eye + fwd,
            up: vec3(0.0, 1.0, 0.0),
            fovy: 70.0f32.to_radians(),
            ..Default::default()
        });
        for i in 0..(NC * NC) {
            let c = vec3(
                ((i % NC) * CS + CS / 2) as f32,
                (H / 2) as f32,
                ((i / NC) * CS + CS / 2) as f32,
            );
            let to = c - eye;
            if to.length() > 28.0 && to.normalize().dot(fwd) < 0.2 {
                continue;
            }
            for m in world.meshes[i].iter() {
                draw_mesh(m);
            }
        }
        if let Some((h, _)) = hit {
            draw_cube_wires(
                vec3(h.0 as f32 + 0.5, h.1 as f32 + 0.5, h.2 as f32 + 0.5),
                vec3(1.01, 1.01, 1.01),
                BLACK,
            );
        }

        // ---- draw 2D
        set_default_camera();
        draw_line(sw / 2.0 - 10.0, sh / 2.0, sw / 2.0 + 10.0, sh / 2.0, 2.0, WHITE);
        draw_line(sw / 2.0, sh / 2.0 - 10.0, sw / 2.0, sh / 2.0 + 10.0, 2.0, WHITE);
        for i in 0..7usize {
            let r = Rect::new(hb_x + i as f32 * slot, 10.0 * u, slot, slot);
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.0, 0.0, 0.0, 0.45));
            let c = block_color(hotbar[i], 2);
            draw_rectangle(r.x + 6.0 * u, r.y + 6.0 * u, r.w - 12.0 * u, r.h - 12.0 * u, c);
            if i == sel {
                draw_rectangle_lines(r.x, r.y, r.w, r.h, 3.0, WHITE);
            }
        }
        ui_button(r_menu, "MENU", Color::new(0.5, 0.2, 0.2, 0.8));
        ui_button(r_jump, "JUMP", Color::new(0.2, 0.4, 0.7, 0.7));
        ui_button(r_mine, "MINE", Color::new(0.7, 0.3, 0.2, 0.7));
        ui_button(r_build, "BUILD", Color::new(0.2, 0.6, 0.3, 0.7));
        if joy_id.is_some() {
            draw_circle_lines(joy_origin.x, joy_origin.y, 60.0 * u, 3.0, Color::new(1.0, 1.0, 1.0, 0.5));
            draw_circle(
                joy_origin.x + joy.x * 60.0 * u,
                joy_origin.y + joy.y * 60.0 * u,
                20.0 * u,
                Color::new(1.0, 1.0, 1.0, 0.5),
            );
        }
        draw_text(&format!("FPS {}", get_fps()), 10.0 * u, sh - 10.0 * u, 18.0 * u, WHITE);

        next_frame().await;
    }
}
