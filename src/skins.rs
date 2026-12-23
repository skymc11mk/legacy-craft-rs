// Original built-in character skins (generated in code) + preview drawing.
// Skin layout: 64x32 texture (front/back regions of head, body, arms, legs).
use macroquad::prelude::*;

type Rgb = (f32, f32, f32);

pub struct Palette {
    pub id: &'static str,
    pub name: &'static str,
    pub hair: Rgb,
    pub skin: Rgb,
    pub shirt: Rgb,
    pub pants: Rgb,
    pub shoe: Rgb,
    pub style: u8, // 0 short hair, 1 long hair, 2 cap
}

pub const BUILTIN: [Palette; 8] = [
    Palette { id: "explorer", name: "Explorer", hair: (0.25, 0.16, 0.09), skin: (0.80, 0.60, 0.46), shirt: (0.0, 0.62, 0.64), pants: (0.20, 0.22, 0.60), shoe: (0.30, 0.30, 0.32), style: 0 },
    Palette { id: "ranger", name: "Ranger", hair: (0.10, 0.09, 0.09), skin: (0.90, 0.73, 0.60), shirt: (0.24, 0.55, 0.24), pants: (0.38, 0.27, 0.15), shoe: (0.20, 0.14, 0.08), style: 1 },
    Palette { id: "miner", name: "Miner", hair: (0.30, 0.30, 0.32), skin: (0.78, 0.58, 0.44), shirt: (0.86, 0.47, 0.16), pants: (0.28, 0.28, 0.32), shoe: (0.15, 0.15, 0.17), style: 2 },
    Palette { id: "wizard", name: "Wizard", hair: (0.85, 0.85, 0.90), skin: (0.92, 0.80, 0.72), shirt: (0.50, 0.25, 0.70), pants: (0.22, 0.12, 0.35), shoe: (0.12, 0.08, 0.18), style: 1 },
    Palette { id: "knight", name: "Knight", hair: (0.35, 0.22, 0.12), skin: (0.90, 0.74, 0.62), shirt: (0.66, 0.69, 0.74), pants: (0.35, 0.37, 0.43), shoe: (0.20, 0.21, 0.25), style: 0 },
    Palette { id: "sailor", name: "Sailor", hair: (0.85, 0.70, 0.30), skin: (0.82, 0.62, 0.48), shirt: (0.90, 0.92, 0.96), pants: (0.12, 0.18, 0.40), shoe: (0.18, 0.18, 0.20), style: 2 },
    Palette { id: "nomad", name: "Nomad", hair: (0.08, 0.07, 0.07), skin: (0.66, 0.46, 0.31), shirt: (0.84, 0.74, 0.46), pants: (0.40, 0.28, 0.16), shoe: (0.24, 0.17, 0.10), style: 1 },
    Palette { id: "frost", name: "Frost", hair: (0.70, 0.82, 0.92), skin: (0.93, 0.84, 0.78), shirt: (0.47, 0.74, 0.90), pants: (0.28, 0.33, 0.42), shoe: (0.17, 0.20, 0.26), style: 0 },
];

fn col(c: Rgb, k: f32) -> Color {
    Color::new((c.0 * k).min(1.0), (c.1 * k).min(1.0), (c.2 * k).min(1.0), 1.0)
}

fn fill(img: &mut Image, x: u32, y: u32, w: u32, h: u32, c: Color) {
    for j in y..(y + h) {
        for i in x..(x + w) {
            img.set_pixel(i, j, c);
        }
    }
}

pub fn make_skin(p: &Palette) -> Texture2D {
    let mut img = Image::gen_image_color(64, 32, Color::new(0.0, 0.0, 0.0, 0.0));
    let skin = col(p.skin, 1.0);
    let hair = col(p.hair, 1.0);
    let cap = col(p.shirt, 0.9);
    let eye = Color::new(0.20, 0.22, 0.45, 1.0);
    let mouth = col(p.skin, 0.72);

    // head: top (8,0) bottom (16,0) right (0,8) front (8,8) left (16,8) back (24,8)
    fill(&mut img, 8, 8, 8, 8, skin);
    fill(&mut img, 0, 8, 8, 8, skin);
    fill(&mut img, 16, 8, 8, 8, skin);
    fill(&mut img, 8, 0, 8, 8, hair);
    fill(&mut img, 16, 0, 8, 8, skin);
    fill(&mut img, 24, 8, 8, 8, hair);
    match p.style {
        0 => {
            fill(&mut img, 8, 8, 8, 2, hair);
            fill(&mut img, 0, 8, 8, 3, hair);
            fill(&mut img, 16, 8, 8, 3, hair);
        }
        1 => {
            fill(&mut img, 8, 8, 8, 2, hair);
            fill(&mut img, 8, 10, 1, 4, hair);
            fill(&mut img, 15, 10, 1, 4, hair);
            fill(&mut img, 0, 8, 8, 8, hair);
            fill(&mut img, 16, 8, 8, 8, hair);
        }
        _ => {
            fill(&mut img, 8, 8, 8, 3, cap);
            fill(&mut img, 8, 11, 8, 1, col(p.shirt, 0.65));
            fill(&mut img, 0, 8, 8, 3, cap);
            fill(&mut img, 16, 8, 8, 3, cap);
            fill(&mut img, 24, 8, 8, 4, cap);
            fill(&mut img, 8, 0, 8, 8, cap);
        }
    }
    fill(&mut img, 9, 12, 2, 1, eye);
    fill(&mut img, 13, 12, 2, 1, eye);
    fill(&mut img, 11, 14, 2, 1, mouth);

    // body: front (20,20) back (32,20)
    fill(&mut img, 20, 20, 8, 12, col(p.shirt, 1.0));
    fill(&mut img, 32, 20, 8, 12, col(p.shirt, 0.82));
    fill(&mut img, 20, 29, 8, 1, col(p.pants, 1.0)); // belt line
    // arms: front (44,20) back (52,20)
    fill(&mut img, 44, 20, 4, 12, col(p.shirt, 1.0));
    fill(&mut img, 44, 29, 4, 3, skin);
    fill(&mut img, 52, 20, 4, 12, col(p.shirt, 0.82));
    fill(&mut img, 52, 29, 4, 3, col(p.skin, 0.9));
    // legs: front (4,20) back (12,20)
    fill(&mut img, 4, 20, 4, 12, col(p.pants, 1.0));
    fill(&mut img, 4, 29, 4, 3, col(p.shoe, 1.0));
    fill(&mut img, 12, 20, 4, 12, col(p.pants, 0.85));
    fill(&mut img, 12, 29, 4, 3, col(p.shoe, 0.9));

    let t = Texture2D::from_image(&img);
    t.set_filter(FilterMode::Nearest);
    t
}

pub fn draw_head(tex: &Texture2D, x: f32, y: f32, s: f32) {
    draw_texture_ex(
        tex,
        x,
        y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(s, s)),
            source: Some(Rect::new(8.0, 8.0, 8.0, 8.0)),
            ..Default::default()
        },
    );
}

// Whole character, 16k wide and 32k tall. back = view from behind.
pub fn draw_body(tex: &Texture2D, x: f32, y: f32, k: f32, back: bool) {
    let part = |sx: f32, sy: f32, sw: f32, sh: f32, dx: f32, dy: f32, flip: bool| {
        draw_texture_ex(
            tex,
            x + dx * k,
            y + dy * k,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(sw * k, sh * k)),
                source: Some(Rect::new(sx, sy, sw, sh)),
                flip_x: flip,
                ..Default::default()
            },
        );
    };
    let (hx, bx, ax, lx) = if back {
        (24.0, 32.0, 52.0, 12.0)
    } else {
        (8.0, 20.0, 44.0, 4.0)
    };
    part(hx, 8.0, 8.0, 8.0, 4.0, 0.0, false);
    part(bx, 20.0, 8.0, 12.0, 4.0, 8.0, false);
    part(ax, 20.0, 4.0, 12.0, 0.0, 8.0, false);
    part(ax, 20.0, 4.0, 12.0, 12.0, 8.0, true);
    part(lx, 20.0, 4.0, 12.0, 4.0, 20.0, false);
    part(lx, 20.0, 4.0, 12.0, 8.0, 20.0, true);
}
