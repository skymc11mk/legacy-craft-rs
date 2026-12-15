use macroquad::prelude::*;

pub struct Player {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

impl Player {
    pub fn new() -> Self {
        Self {
            pos: vec3(10.0, 8.0, 10.0),
            yaw: 0.0,
            pitch: -0.2,
        }
    }

    pub fn forward(&self) -> Vec3 {
        vec3(
            self.yaw.cos() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.sin() * self.pitch.cos(),
        )
        .normalize()
    }

    pub fn update(&mut self, dt: f32, touch_move: Vec2, touch_look: Vec2) {
        let speed = 6.5 * dt;
        let rot_speed = 1.9 * dt;

        if is_key_down(KeyCode::Left) {
            self.yaw -= rot_speed;
        }
        if is_key_down(KeyCode::Right) {
            self.yaw += rot_speed;
        }
        if is_key_down(KeyCode::Up) {
            self.pitch = (self.pitch + rot_speed).min(1.4);
        }
        if is_key_down(KeyCode::Down) {
            self.pitch = (self.pitch - rot_speed).max(-1.4);
        }

        self.yaw += touch_look.x * rot_speed * 1.4;
        self.pitch = (self.pitch + touch_look.y * rot_speed * 1.4).clamp(-1.4, 1.4);

        let flat_forward = vec3(self.yaw.cos(), 0.0, self.yaw.sin()).normalize();
        let right = vec3(-flat_forward.z, 0.0, flat_forward.x);

        let mut move_dir = Vec3::ZERO;
        if is_key_down(KeyCode::W) {
            move_dir += flat_forward;
        }
        if is_key_down(KeyCode::S) {
            move_dir -= flat_forward;
        }
        if is_key_down(KeyCode::D) {
            move_dir += right;
        }
        if is_key_down(KeyCode::A) {
            move_dir -= right;
        }
        if is_key_down(KeyCode::Space) {
            move_dir.y += 1.0;
        }
        if is_key_down(KeyCode::LeftShift) {
            move_dir.y -= 1.0;
        }

        move_dir += flat_forward * touch_move.y + right * touch_move.x;

        if move_dir.length_squared() > 0.0 {
            self.pos += move_dir.normalize() * speed;
        }
    }
}
