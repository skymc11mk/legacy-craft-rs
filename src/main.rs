// Legacy Craft Launcher - v2 UI
// offline accounts, original skins, GitHub downloads.
mod craft;
mod game;
mod skins;

use macroquad::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use std::time::Duration;

const REPO: &str = "skymc11mk/legacy-craft-rs";
const PACKAGE: &str = "com.skymc11mk.legacycraft";
const MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/skymc11mk/legacy-craft-rs/main/launcher/manifest.json";

// ---------------------------------------------------------------- theme
const BG_TOP: Color = Color::new(0.060, 0.068, 0.120, 1.0);
const BG_BOT: Color = Color::new(0.028, 0.032, 0.058, 1.0);
const DARK: Color = Color::new(0.050, 0.056, 0.098, 1.0);
const SURF: Color = Color::new(0.100, 0.112, 0.176, 1.0);
const SURF2: Color = Color::new(0.145, 0.160, 0.240, 1.0);
const BORDER: Color = Color::new(0.210, 0.230, 0.330, 1.0);
const ACC: Color = Color::new(0.20, 0.76, 0.50, 1.0);
const BLUE: Color = Color::new(0.20, 0.52, 0.86, 1.0);
const DANGER: Color = Color::new(0.45, 0.16, 0.18, 1.0);
const ORANGE: Color = Color::new(0.96, 0.62, 0.16, 1.0);
const MUTED: Color = Color::new(0.60, 0.65, 0.74, 1.0);
const TEXT: Color = Color::new(0.95, 0.96, 0.98, 1.0);

// ---------------------------------------------------------------- session
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct Session {
    pub username: String,
    pub skin_path: Option<PathBuf>,
    pub version: String,
    pub data_dir: PathBuf,
    pub version_dir: PathBuf,
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

#[allow(dead_code)]
pub fn current_session() -> Option<Session> {
    match SESSION.lock() {
        Ok(g) => g.clone(),
        Err(_) => None,
    }
}

// ---------------------------------------------------------------- paths
#[cfg(target_os = "android")]
fn data_dir() -> PathBuf {
    PathBuf::from(format!("/data/data/{}/files", PACKAGE))
}

#[cfg(not(target_os = "android"))]
fn data_dir() -> PathBuf {
    PathBuf::from("legacy_craft_data")
}

fn skin_dir() -> PathBuf {
    data_dir().join("skins")
}

// ---------------------------------------------------------------- data
#[derive(Serialize, Deserialize, Clone, Default)]
struct Profile {
    name: String,
    #[serde(default)]
    skin: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
struct Config {
    #[serde(default)]
    profiles: Vec<Profile>,
    #[serde(default)]
    selected_profile: usize,
    #[serde(default)]
    selected_version: String,
    #[serde(default)]
    installed: HashMap<String, u32>,
}

impl Config {
    fn load() -> Config {
        match fs::read(data_dir().join("config.json")) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_default(),
            Err(_) => Config::default(),
        }
    }
    fn save(&self) {
        let _ = fs::create_dir_all(data_dir());
        if let Ok(s) = serde_json::to_vec_pretty(self) {
            let _ = fs::write(data_dir().join("config.json"), s);
        }
    }
}

#[derive(Deserialize, Clone, Default)]
struct FileEntry {
    path: String,
    url: String,
}

#[derive(Deserialize, Clone, Default)]
struct VersionEntry {
    id: String,
    name: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    rev: u32,
    #[serde(default)]
    files: Vec<FileEntry>,
}

#[derive(Deserialize, Clone, Default)]
struct SkinEntry {
    name: String,
    url: String,
}

#[derive(Deserialize, Clone, Default)]
struct Manifest {
    #[serde(default)]
    versions: Vec<VersionEntry>,
    #[serde(default)]
    skins: Vec<SkinEntry>,
}

// ---------------------------------------------------------------- helpers
fn safe_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 48
        && !s.contains("..")
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
}

fn safe_rel(s: &str) -> bool {
    !s.is_empty() && !s.starts_with('/') && !s.contains("..") && !s.contains('\\')
}

fn valid_name(s: &str) -> Result<(), String> {
    let n = s.chars().count();
    if n < 3 || n > 16 {
        return Err("Name must be 3-16 characters".to_string());
    }
    if !s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err("Only letters, digits and _".to_string());
    }
    Ok(())
}

fn valid_png(b: &[u8]) -> bool {
    if b.len() < 33 || b.len() > 2_000_000 {
        return false;
    }
    if b[..8] != [0x89u8, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] {
        return false;
    }
    let w = u32::from_be_bytes([b[16], b[17], b[18], b[19]]);
    let h = u32::from_be_bytes([b[20], b[21], b[22], b[23]]);
    w == 64 && (h == 32 || h == 64)
}

fn http_get(url: &str) -> Result<Vec<u8>, String> {
    let resp = ureq::get(url)
        .timeout(Duration::from_secs(30))
        .call()
        .map_err(|e| e.to_string())?;
    let mut buf: Vec<u8> = Vec::new();
    resp.into_reader()
        .take(64 * 1024 * 1024)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    Ok(buf)
}

// ---------------------------------------------------------------- network threads
enum Net {
    Manifest(Result<Manifest, String>),
    Progress(usize, usize, String),
    Installed(String, Result<u32, String>),
    SkinReady(String, Result<(), String>),
}

fn spawn_manifest(tx: Sender<Net>, url: String) {
    std::thread::spawn(move || {
        let r = http_get(&url).and_then(|b| {
            serde_json::from_slice::<Manifest>(&b).map_err(|e| format!("bad manifest: {}", e))
        });
        let _ = tx.send(Net::Manifest(r));
    });
}

fn spawn_install(tx: Sender<Net>, v: VersionEntry) {
    std::thread::spawn(move || {
        let total = v.files.len();
        let base = data_dir().join("versions").join(&v.id);
        let res: Result<(), String> = (|| {
            if !safe_id(&v.id) {
                return Err("bad version id".to_string());
            }
            fs::create_dir_all(&base).map_err(|e| e.to_string())?;
            for (i, f) in v.files.iter().enumerate() {
                if !safe_rel(&f.path) {
                    return Err(format!("unsafe path {}", f.path));
                }
                let _ = tx.send(Net::Progress(i, total, f.path.clone()));
                let bytes = http_get(&f.url)?;
                let dest = base.join(&f.path);
                if let Some(p) = dest.parent() {
                    fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                fs::write(&dest, bytes).map_err(|e| e.to_string())?;
            }
            Ok(())
        })();
        let _ = tx.send(Net::Installed(v.id.clone(), res.map(|_| v.rev)));
    });
}

fn spawn_skin(tx: Sender<Net>, name: String, url: String) {
    std::thread::spawn(move || {
        let res: Result<(), String> = (|| {
            let b = http_get(&url)?;
            if !valid_png(&b) {
                return Err("not a valid 64x32/64x64 PNG".to_string());
            }
            fs::create_dir_all(skin_dir()).map_err(|e| e.to_string())?;
            fs::write(skin_dir().join(format!("{}.png", name)), b).map_err(|e| e.to_string())?;
            Ok(())
        })();
        let _ = tx.send(Net::SkinReady(name.clone(), res));
    });
}

// ---------------------------------------------------------------- drawing primitives
fn lighten(c: Color, k: f32) -> Color {
    Color::new((c.r * k).min(1.0), (c.g * k).min(1.0), (c.b * k).min(1.0), c.a)
}

// Rounded rectangle as a triangle fan (correct with translucent colours).
fn rrect(x: f32, y: f32, w: f32, h: f32, r: f32, c: Color) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    if r < 1.0 {
        draw_rectangle(x, y, w, h, c);
        return;
    }
    let corners: [(f32, f32, f32); 4] = [
        (x + w - r, y + r, -90.0),
        (x + w - r, y + h - r, 0.0),
        (x + r, y + h - r, 90.0),
        (x + r, y + r, 180.0),
    ];
    let mut pts: Vec<Vec2> = Vec::with_capacity(32);
    for corner in corners.iter() {
        let (ox, oy, start) = *corner;
        for i in 0..=6 {
            let a = (start + 90.0 * (i as f32) / 6.0).to_radians();
            pts.push(vec2(ox + r * a.cos(), oy + r * a.sin()));
        }
    }
    let ctr = vec2(x + w / 2.0, y + h / 2.0);
    let n = pts.len();
    for i in 0..n {
        draw_triangle(ctr, pts[i], pts[(i + 1) % n], c);
    }
}

// Card with soft shadow and 1px border.
fn card(x: f32, y: f32, w: f32, h: f32, r: f32, fill: Color, border: Color, u: f32) {
    rrect(x, y + 3.0 * u, w, h, r, Color::new(0.02, 0.022, 0.045, 1.0));
    rrect(x - 1.0, y - 1.0, w + 2.0, h + 2.0, r + 1.0, border);
    rrect(x, y, w, h, r, fill);
}

fn draw_cube(cx: f32, cy: f32, s: f32, alpha: f32) {
    let k = 0.866;
    let top = [
        vec2(cx, cy - s),
        vec2(cx + s * k, cy - s * 0.5),
        vec2(cx, cy),
        vec2(cx - s * k, cy - s * 0.5),
    ];
    let left = [
        vec2(cx - s * k, cy - s * 0.5),
        vec2(cx, cy),
        vec2(cx, cy + s),
        vec2(cx - s * k, cy + s * 0.5),
    ];
    let right = [
        vec2(cx + s * k, cy - s * 0.5),
        vec2(cx, cy),
        vec2(cx, cy + s),
        vec2(cx + s * k, cy + s * 0.5),
    ];
    let quad = |q: &[Vec2; 4], c: Color| {
        draw_triangle(q[0], q[1], q[2], c);
        draw_triangle(q[0], q[2], q[3], c);
    };
    quad(&top, Color::new(0.25, 0.80, 0.52, alpha));
    quad(&left, Color::new(0.18, 0.50, 0.82, alpha));
    quad(&right, Color::new(0.12, 0.36, 0.64, alpha));
}

// 0 play, 1 user, 2 skins (character), 3 settings (gear)
fn icon(kind: usize, cx: f32, cy: f32, s: f32, c: Color) {
    match kind {
        0 => {
            draw_triangle(
                vec2(cx - s * 0.30, cy - s * 0.50),
                vec2(cx - s * 0.30, cy + s * 0.50),
                vec2(cx + s * 0.52, cy),
                c,
            );
        }
        1 => {
            draw_circle(cx, cy - s * 0.22, s * 0.26, c);
            rrect(cx - s * 0.46, cy + s * 0.12, s * 0.92, s * 0.46, s * 0.22, c);
        }
        2 => {
            draw_rectangle(cx - s * 0.18, cy - s * 0.58, s * 0.36, s * 0.34, c);
            draw_rectangle(cx - s * 0.26, cy - s * 0.20, s * 0.52, s * 0.46, c);
            draw_rectangle(cx - s * 0.46, cy - s * 0.20, s * 0.16, s * 0.46, c);
            draw_rectangle(cx + s * 0.30, cy - s * 0.20, s * 0.16, s * 0.46, c);
            draw_rectangle(cx - s * 0.24, cy + s * 0.30, s * 0.20, s * 0.30, c);
            draw_rectangle(cx + s * 0.04, cy + s * 0.30, s * 0.20, s * 0.30, c);
        }
        _ => {
            draw_circle_lines(cx, cy, s * 0.30, s * 0.12, c);
            for i in 0..8 {
                let a = (i as f32 * 45.0).to_radians();
                draw_line(
                    cx + a.cos() * s * 0.38,
                    cy + a.sin() * s * 0.38,
                    cx + a.cos() * s * 0.56,
                    cy + a.sin() * s * 0.56,
                    s * 0.14,
                    c,
                );
            }
        }
    }
}

struct Fonts {
    reg: Font,
    bold: Font,
}

// ---------------------------------------------------------------- app
#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Play = 0,
    Accounts = 1,
    Skins = 2,
    About = 3,
}

enum Action {
    Launch,
}

struct Osk {
    text: String,
    shift: bool,
    error: String,
    born: u64,
}

struct SkinItem {
    id: String,
    label: String,
    kind: u8, // 0 built-in, 1 downloaded, 2 online
    url: String,
}

struct App {
    cfg: Config,
    manifest: Option<Manifest>,
    loading: bool,
    manifest_err: String,
    tab: Tab,
    tx: Sender<Net>,
    rx: Receiver<Net>,
    installing: Option<(String, usize, usize, String)>,
    dl_skin: Option<String>,
    toast: Option<(String, f64)>,
    scroll: [f32; 4],
    max_scroll: [f32; 4],
    fonts: Fonts,
    builtin: Vec<Texture2D>,
    textures: HashMap<String, Texture2D>,
    local_skins: Vec<String>,
    skin_filter: usize,
    skin_back: bool,
    osk: Option<Osk>,
    crash: Option<String>,
    u: f32,
    portrait: bool,
    time: f32,
    mouse: Vec2,
    last: Vec2,
    press: Vec2,
    drag: f32,
    down: bool,
    released: bool,
    view: (f32, f32),
    blocked: bool,
    frame: u64,
}

impl App {
    fn new() -> App {
        let (tx, rx) = channel::<Net>();
        let mut cfg = Config::load();
        if cfg.selected_profile >= cfg.profiles.len() {
            cfg.selected_profile = 0;
        }
        let dd = data_dir();
        let crash_file = fs::read_to_string(dd.join("crash.log"))
            .ok()
            .filter(|s| !s.trim().is_empty());
        let unexpected = dd.join("running.marker").exists();
        let crash = match (crash_file, unexpected) {
            (Some(c), _) => Some(c),
            (None, true) => Some(
                "The game closed without an error message (native crash, or the system closed it)."
                    .to_string(),
            ),
            _ => None,
        };
        let _ = fs::remove_file(dd.join("running.marker"));
        let fonts = Fonts {
            reg: load_ttf_font_from_bytes(include_bytes!("../assets/fonts/DejaVuSans.ttf"))
                .expect("font"),
            bold: load_ttf_font_from_bytes(include_bytes!("../assets/fonts/DejaVuSans-Bold.ttf"))
                .expect("font"),
        };
        let mut builtin: Vec<Texture2D> = Vec::new();
        for p in skins::BUILTIN.iter() {
            builtin.push(skins::make_skin(p));
        }
        let mut app = App {
            cfg,
            manifest: None,
            loading: false,
            manifest_err: String::new(),
            tab: Tab::Play,
            tx,
            rx,
            installing: None,
            dl_skin: None,
            toast: None,
            scroll: [0.0; 4],
            max_scroll: [0.0; 4],
            fonts,
            builtin,
            textures: HashMap::new(),
            local_skins: Vec::new(),
            skin_filter: 0,
            skin_back: false,
            osk: None,
            crash,
            u: 1.0,
            portrait: true,
            time: 0.0,
            mouse: vec2(0.0, 0.0),
            last: vec2(0.0, 0.0),
            press: vec2(-1000.0, -1000.0),
            drag: 0.0,
            down: false,
            released: false,
            view: (0.0, 10000.0),
            blocked: false,
            frame: 0,
        };
        app.refresh_skins();
        app
    }

    // ------------------------------------------------------------ text
    fn t(&self, s: &str, x: f32, y: f32, size: f32, c: Color) {
        draw_text_ex(
            s,
            x,
            y,
            TextParams {
                font: Some(&self.fonts.reg),
                font_size: size.round() as u16,
                color: c,
                ..Default::default()
            },
        );
    }

    fn tb(&self, s: &str, x: f32, y: f32, size: f32, c: Color) {
        draw_text_ex(
            s,
            x,
            y,
            TextParams {
                font: Some(&self.fonts.bold),
                font_size: size.round() as u16,
                color: c,
                ..Default::default()
            },
        );
    }

    fn tw(&self, s: &str, size: f32, bold: bool) -> f32 {
        let f = if bold { &self.fonts.bold } else { &self.fonts.reg };
        measure_text(s, Some(f), size.round() as u16, 1.0).width
    }

    // centered horizontally at cx and vertically at cy
    fn tc(&self, s: &str, cx: f32, cy: f32, size: f32, c: Color, bold: bool) {
        let w = self.tw(s, size, bold);
        if bold {
            self.tb(s, cx - w / 2.0, cy + size * 0.35, size, c);
        } else {
            self.t(s, cx - w / 2.0, cy + size * 0.35, size, c);
        }
    }

    fn fit(&self, s: &str, max_w: f32, size: f32, bold: bool) -> String {
        if self.tw(s, size, bold) <= max_w {
            return s.to_string();
        }
        let mut out = String::new();
        for ch in s.chars() {
            let mut t = out.clone();
            t.push(ch);
            t.push_str("..");
            if self.tw(&t, size, bold) > max_w {
                break;
            }
            out.push(ch);
        }
        out.push_str("..");
        out
    }

    fn wrap(&self, s: &str, max_w: f32, size: f32) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for raw in s.lines() {
            let mut cur = String::new();
            for word in raw.split_whitespace() {
                let t = if cur.is_empty() {
                    word.to_string()
                } else {
                    format!("{} {}", cur, word)
                };
                if self.tw(&t, size, false) > max_w && !cur.is_empty() {
                    lines.push(cur);
                    cur = word.to_string();
                } else {
                    cur = t;
                }
            }
            lines.push(cur);
        }
        lines
    }

    fn say(&mut self, msg: String) {
        self.toast = Some((msg, get_time()));
    }

    fn profile(&self) -> Option<Profile> {
        self.cfg.profiles.get(self.cfg.selected_profile).cloned()
    }

    fn fetch_manifest(&mut self) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.manifest_err.clear();
        spawn_manifest(self.tx.clone(), MANIFEST_URL.to_string());
    }

    // ------------------------------------------------------------ skins state
    fn refresh_skins(&mut self) {
        let mut v: Vec<String> = Vec::new();
        if let Ok(rd) = fs::read_dir(skin_dir()) {
            for e in rd.flatten() {
                let p = e.path();
                let is_png = p.extension().and_then(|x| x.to_str()) == Some("png");
                if is_png {
                    if let Some(n) = p.file_stem().and_then(|x| x.to_str()) {
                        if safe_id(n) {
                            v.push(n.to_string());
                        }
                    }
                }
            }
        }
        v.sort();
        self.local_skins = v;
        self.textures.clear();
    }

    fn skin_tex(&mut self, id: &str) -> Texture2D {
        if id.is_empty() {
            return self.builtin[0].clone();
        }
        if let Some(rest) = id.strip_prefix("b:") {
            for (i, p) in skins::BUILTIN.iter().enumerate() {
                if p.id == rest {
                    return self.builtin[i].clone();
                }
            }
            return self.builtin[0].clone();
        }
        if let Some(t) = self.textures.get(id) {
            return t.clone();
        }
        let path = skin_dir().join(format!("{}.png", id));
        match fs::read(&path) {
            Ok(b) => {
                if valid_png(&b) {
                    let t = Texture2D::from_file_with_format(&b, None);
                    t.set_filter(FilterMode::Nearest);
                    self.textures.insert(id.to_string(), t.clone());
                    t
                } else {
                    let _ = fs::remove_file(&path);
                    self.builtin[0].clone()
                }
            }
            Err(_) => self.builtin[0].clone(),
        }
    }

    fn set_skin(&mut self, id: &str) {
        let idx = self.cfg.selected_profile;
        if let Some(p) = self.cfg.profiles.get_mut(idx) {
            p.skin = id.to_string();
        }
        self.cfg.save();
    }

    fn add_profile(&mut self, name: String) {
        self.cfg.profiles.push(Profile {
            name,
            skin: String::new(),
        });
        self.cfg.selected_profile = self.cfg.profiles.len() - 1;
        self.cfg.save();
    }

    // ------------------------------------------------------------ layout + input
    fn regions(&self) -> (Rect, Rect) {
        let u = self.u;
        let sw = screen_width();
        let sh = screen_height();
        if self.portrait {
            (
                Rect::new(0.0, sh - 62.0 * u, sw, 62.0 * u),
                Rect::new(0.0, 58.0 * u, sw, sh - 58.0 * u - 62.0 * u),
            )
        } else {
            (
                Rect::new(0.0, 0.0, 176.0 * u, sh),
                Rect::new(176.0 * u, 0.0, sw - 176.0 * u, sh),
            )
        }
    }

    fn content_range(&self) -> (f32, f32) {
        let (_, body) = self.regions();
        let mut bottom = body.y + body.h;
        if self.tab == Tab::Play {
            bottom -= 92.0 * self.u;
        }
        (body.y, bottom)
    }

    fn column(&self) -> (f32, f32) {
        let (_, body) = self.regions();
        let pad = 14.0 * self.u;
        let mut w = body.w - 2.0 * pad;
        if !self.portrait {
            w = w.min(720.0 * self.u);
        }
        (body.x + (body.w - w) / 2.0, w)
    }

    fn pointer(&mut self) {
        self.frame += 1;
        let dt = get_frame_time().min(0.1);
        self.time += dt;
        let sw = screen_width();
        let sh = screen_height();
        self.portrait = sw < sh * 1.1;
        let base = if self.portrait { sw / 480.0 } else { sh / 480.0 };
        self.u = base.max(0.5).min(3.0);
        let (mx, my) = mouse_position();
        self.mouse = vec2(mx, my);
        let pressed = is_mouse_button_pressed(MouseButton::Left);
        self.down = is_mouse_button_down(MouseButton::Left);
        self.released = is_mouse_button_released(MouseButton::Left);
        if pressed {
            self.press = self.mouse;
            self.drag = 0.0;
            self.last = self.mouse;
        }
        if self.down {
            let d = self.mouse - self.last;
            self.drag += d.length();
            if self.osk.is_none() && self.drag > 8.0 * self.u {
                let (t, b) = self.content_range();
                if self.press.y >= t && self.press.y <= b {
                    let i = self.tab as usize;
                    self.scroll[i] -= d.y;
                }
            }
        }
        self.last = self.mouse;
        let i = self.tab as usize;
        let m = self.max_scroll[i].max(0.0);
        self.scroll[i] = self.scroll[i].max(0.0).min(m);
    }

    fn clicked(&self, r: Rect) -> bool {
        !self.blocked
            && self.released
            && self.drag < 14.0 * self.u
            && r.contains(self.press)
            && self.press.y >= self.view.0
            && self.press.y <= self.view.1
    }

    fn pressing(&self, r: Rect) -> bool {
        !self.blocked
            && self.down
            && r.contains(self.press)
            && r.contains(self.mouse)
            && self.drag < 14.0 * self.u
    }

    // primary (filled, 3D) button
    fn pbutton(&self, r: Rect, label: &str, base: Color, enabled: bool) -> bool {
        let u = self.u;
        let pressed = enabled && self.pressing(r);
        let off = if pressed { 3.0 * u } else { 0.0 };
        let fill = if enabled { base } else { Color::new(0.22, 0.24, 0.30, 1.0) };
        let low = Color::new(fill.r * 0.55, fill.g * 0.55, fill.b * 0.55, 1.0);
        let rad = (r.h * 0.28).min(16.0 * u);
        rrect(r.x, r.y + 4.0 * u, r.w, r.h, rad, low);
        rrect(r.x, r.y + off, r.w, r.h, rad, fill);
        let size = (r.h * 0.36).min(26.0 * u);
        let fg = if enabled { WHITE } else { MUTED };
        self.tc(label, r.x + r.w / 2.0, r.y + off + r.h / 2.0, size, fg, true);
        enabled && self.clicked(r)
    }

    // secondary (flat) button
    fn sbutton(&self, r: Rect, label: &str, bg: Color) -> bool {
        let u = self.u;
        let hot = self.pressing(r);
        let c = if hot { lighten(bg, 1.35) } else { bg };
        rrect(r.x - 1.0, r.y - 1.0, r.w + 2.0, r.h + 2.0, r.h * 0.3 + 1.0, BORDER);
        rrect(r.x, r.y, r.w, r.h, r.h * 0.3, c);
        let size = (r.h * 0.42).min(18.0 * u);
        self.tc(label, r.x + r.w / 2.0, r.y + r.h / 2.0, size, TEXT, true);
        self.clicked(r)
    }

    fn chip(&self, x: f32, y: f32, label: &str, bg: Color, fg: Color) -> f32 {
        let u = self.u;
        let size = 13.0 * u;
        let w = self.tw(label, size, true) + 20.0 * u;
        rrect(x, y, w, 24.0 * u, 12.0 * u, bg);
        self.tc(label, x + w / 2.0, y + 12.0 * u, size, fg, true);
        w
    }

    fn set_max(&mut self, idx: usize, content_h: f32) {
        let (t, b) = self.content_range();
        self.max_scroll[idx] = (content_h - (b - t)).max(0.0);
    }

    // ------------------------------------------------------------ network results
    fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Net::Manifest(r) => {
                    self.loading = false;
                    match r {
                        Ok(mf) => {
                            self.manifest = Some(mf);
                            self.manifest_err.clear();
                            if self.cfg.selected_version.is_empty() {
                                let first = self
                                    .manifest
                                    .as_ref()
                                    .and_then(|x| x.versions.first())
                                    .map(|v| v.id.clone());
                                if let Some(id) = first {
                                    self.cfg.selected_version = id;
                                }
                            }
                        }
                        Err(e) => {
                            self.manifest_err = e;
                        }
                    }
                }
                Net::Progress(i, t, l) => {
                    if let Some(s) = self.installing.as_mut() {
                        s.1 = i;
                        s.2 = t;
                        s.3 = l;
                    }
                }
                Net::Installed(id, r) => {
                    self.installing = None;
                    match r {
                        Ok(rev) => {
                            self.cfg.installed.insert(id.clone(), rev);
                            self.cfg.save();
                            self.say(format!("Installed {}", id));
                        }
                        Err(e) => self.say(format!("Install failed: {}", e)),
                    }
                }
                Net::SkinReady(name, r) => {
                    self.dl_skin = None;
                    match r {
                        Ok(()) => {
                            self.refresh_skins();
                            self.set_skin(&name);
                            self.say(format!("Skin {} ready", name));
                        }
                        Err(e) => self.say(format!("Skin failed: {}", e)),
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------ background
    fn background(&self) {
        let sw = screen_width();
        let sh = screen_height();
        let n = 28;
        for i in 0..n {
            let k = i as f32 / (n - 1) as f32;
            let c = Color::new(
                BG_TOP.r + (BG_BOT.r - BG_TOP.r) * k,
                BG_TOP.g + (BG_BOT.g - BG_TOP.g) * k,
                BG_TOP.b + (BG_BOT.b - BG_TOP.b) * k,
                1.0,
            );
            let y0 = sh * i as f32 / n as f32;
            draw_rectangle(0.0, y0, sw, sh / n as f32 + 1.0, c);
        }
        draw_circle(sw * 0.15, sh * 0.2, sh * 0.35, Color::new(0.20, 0.55, 0.90, 0.05));
        draw_circle(sw * 0.90, sh * 0.85, sh * 0.40, Color::new(0.20, 0.80, 0.50, 0.05));
        for i in 0..7 {
            let f = i as f32;
            let px = ((f * 0.137 + self.time * 0.012 * (1.0 + f * 0.1)) % 1.0) * (sw + 120.0) - 60.0;
            let py = (0.12 + (f * 0.29) % 0.8) * sh + (self.time * 0.5 + f * 2.0).sin() * 14.0 * self.u;
            draw_cube(px, py, (14.0 + f * 3.0) * self.u, 0.05);
        }
    }

    // ------------------------------------------------------------ chrome (nav, header)
    fn chrome(&mut self) {
        let u = self.u;
        let sw = screen_width();
        let sh = screen_height();
        self.view = (0.0, sh);
        let (nav, _) = self.regions();
        let items: [(Tab, &str, usize); 4] = [
            (Tab::Play, "Play", 0),
            (Tab::Accounts, "Accounts", 1),
            (Tab::Skins, "Skins", 2),
            (Tab::About, "About", 3),
        ];
        if self.portrait {
            draw_rectangle(0.0, 0.0, sw, 58.0 * u, DARK);
            draw_line(0.0, 58.0 * u, sw, 58.0 * u, 1.0, BORDER);
            draw_cube(30.0 * u, 29.0 * u, 13.0 * u, 1.0);
            self.tb("LEGACY CRAFT", 54.0 * u, 36.0 * u, 22.0 * u, TEXT);
            if let Some(p) = self.profile() {
                let t = self.skin_tex(&p.skin);
                skins::draw_head(&t, sw - 46.0 * u, 12.0 * u, 34.0 * u);
            }
            draw_rectangle(nav.x, nav.y, nav.w, nav.h, DARK);
            draw_line(nav.x, nav.y, nav.x + nav.w, nav.y, 1.0, BORDER);
            let iw = nav.w / 4.0;
            for (i, item) in items.iter().enumerate() {
                let (tab, label, ic) = *item;
                let r = Rect::new(nav.x + i as f32 * iw, nav.y, iw, nav.h);
                let on = self.tab == tab;
                let c = if on { ACC } else { MUTED };
                if on {
                    draw_rectangle(r.x + iw * 0.25, r.y, iw * 0.5, 3.0 * u, ACC);
                }
                icon(ic, r.x + iw / 2.0, r.y + 22.0 * u, 20.0 * u, c);
                self.tc(label, r.x + iw / 2.0, r.y + 46.0 * u, 12.0 * u, c, on);
                if self.clicked(r) {
                    self.tab = tab;
                }
            }
        } else {
            draw_rectangle(nav.x, nav.y, nav.w, nav.h, DARK);
            draw_line(nav.x + nav.w, 0.0, nav.x + nav.w, sh, 1.0, BORDER);
            draw_cube(34.0 * u, 40.0 * u, 15.0 * u, 1.0);
            self.tb("LEGACY", 62.0 * u, 36.0 * u, 18.0 * u, TEXT);
            self.t("CRAFT", 62.0 * u, 54.0 * u, 14.0 * u, ACC);
            for (i, item) in items.iter().enumerate() {
                let (tab, label, ic) = *item;
                let r = Rect::new(10.0 * u, 92.0 * u + i as f32 * 50.0 * u, nav.w - 20.0 * u, 42.0 * u);
                let on = self.tab == tab;
                if on {
                    rrect(r.x, r.y, r.w, r.h, 12.0 * u, SURF2);
                    draw_rectangle(r.x, r.y + 8.0 * u, 3.0 * u, r.h - 16.0 * u, ACC);
                } else if self.pressing(r) {
                    rrect(r.x, r.y, r.w, r.h, 12.0 * u, SURF);
                }
                let c = if on { ACC } else { MUTED };
                icon(ic, r.x + 26.0 * u, r.y + r.h / 2.0, 19.0 * u, c);
                if on {
                    self.tb(label, r.x + 48.0 * u, r.y + r.h / 2.0 + 5.5 * u, 16.0 * u, TEXT);
                } else {
                    self.t(label, r.x + 48.0 * u, r.y + r.h / 2.0 + 5.5 * u, 16.0 * u, MUTED);
                }
                if self.clicked(r) {
                    self.tab = tab;
                }
            }
            // account chip at the bottom
            let r = Rect::new(10.0 * u, sh - 66.0 * u, nav.w - 20.0 * u, 54.0 * u);
            rrect(r.x, r.y, r.w, r.h, 12.0 * u, SURF);
            match self.profile() {
                Some(p) => {
                    let t = self.skin_tex(&p.skin);
                    skins::draw_head(&t, r.x + 10.0 * u, r.y + 10.0 * u, 34.0 * u);
                    let n = self.fit(&p.name, r.w - 62.0 * u, 15.0 * u, true);
                    self.tb(&n, r.x + 54.0 * u, r.y + 26.0 * u, 15.0 * u, TEXT);
                    self.t("Offline", r.x + 54.0 * u, r.y + 43.0 * u, 12.0 * u, MUTED);
                }
                None => {
                    self.tb("Add account", r.x + 14.0 * u, r.y + 32.0 * u, 15.0 * u, ORANGE);
                }
            }
            if self.clicked(r) {
                self.tab = Tab::Accounts;
            }
        }

        if let Some((msg, t0)) = self.toast.clone() {
            if get_time() - t0 < 3.2 {
                let (_, body) = self.regions();
                let w = (self.tw(&msg, 15.0 * u, true) + 40.0 * u).min(body.w - 20.0 * u);
                let bx = body.x + (body.w - w) / 2.0;
                let mut by = body.y + body.h - 60.0 * u;
                if self.tab == Tab::Play {
                    by = body.y + body.h - 110.0 * u;
                }
                rrect(bx, by, w, 40.0 * u, 14.0 * u, Color::new(0.02, 0.02, 0.04, 0.94));
                let s = self.fit(&msg, w - 24.0 * u, 15.0 * u, true);
                self.tc(&s, bx + w / 2.0, by + 20.0 * u, 15.0 * u, WHITE, true);
            } else {
                self.toast = None;
            }
        }
    }

    // ------------------------------------------------------------ PLAY
    fn tab_play(&mut self) {
        let u = self.u;
        let (top, bottom) = self.content_range();
        self.view = (top, bottom);
        let (x, w) = self.column();
        let pad = 14.0 * u;
        let start = top + pad - self.scroll[0];
        let mut y = start;

        if let Some(c) = self.crash.clone() {
            let lines = self.wrap(&c, w - 28.0 * u, 14.0 * u);
            let shown = lines.len().min(8);
            let h = (50.0 + shown as f32 * 18.0 + 56.0) * u;
            card(x, y, w, h, 16.0 * u, Color::new(0.22, 0.09, 0.10, 1.0), Color::new(0.5, 0.2, 0.2, 1.0), u);
            self.tb("Last session crashed", x + 16.0 * u, y + 30.0 * u, 18.0 * u, Color::new(1.0, 0.65, 0.65, 1.0));
            for (i, l) in lines.iter().take(shown).enumerate() {
                let s = self.fit(l, w - 28.0 * u, 14.0 * u, false);
                self.t(&s, x + 16.0 * u, y + (54.0 + i as f32 * 18.0) * u, 14.0 * u, TEXT);
            }
            let br = Rect::new(x + w - 116.0 * u, y + h - 48.0 * u, 100.0 * u, 36.0 * u);
            if self.sbutton(br, "Dismiss", DANGER) {
                self.crash = None;
                let _ = fs::remove_file(data_dir().join("crash.log"));
            }
            y += h + pad;
        }

        // hero banner
        let hh = 150.0 * u;
        card(x, y, w, hh, 20.0 * u, Color::new(0.09, 0.17, 0.30, 1.0), BORDER, u);
        draw_circle(x + w * 0.80, y + hh * 0.5, hh * 0.40, Color::new(0.20, 0.80, 0.55, 0.13));
        draw_circle(x + w * 0.62, y + hh * 0.62, hh * 0.26, Color::new(0.20, 0.55, 0.95, 0.12));
        for i in 0..3 {
            let f = i as f32;
            let cxp = x + w - (58.0 + f * 56.0) * u;
            let cyp = y + hh * 0.56 + (self.time * 1.3 + f * 1.7).sin() * 7.0 * u;
            draw_cube(cxp, cyp, (22.0 - f * 3.0) * u, 0.95);
        }
        self.tb("LEGACY CRAFT", x + 22.0 * u, y + 50.0 * u, 30.0 * u, TEXT);
        let sel_name = match &self.manifest {
            Some(m) => m
                .versions
                .iter()
                .find(|v| v.id == self.cfg.selected_version)
                .map(|v| v.name.clone())
                .unwrap_or_default(),
            None => String::new(),
        };
        let sub = if sel_name.is_empty() { "Pick a version below".to_string() } else { sel_name };
        let sub = self.fit(&sub, w * 0.55, 16.0 * u, false);
        self.t(&sub, x + 22.0 * u, y + 78.0 * u, 16.0 * u, Color::new(0.75, 0.84, 0.95, 1.0));
        let mut cx = x + 22.0 * u;
        let who = match self.profile() {
            Some(p) => p.name,
            None => "No account".to_string(),
        };
        cx += self.chip(cx, y + 100.0 * u, &who, Color::new(0.14, 0.28, 0.48, 1.0), TEXT) + 8.0 * u;
        self.chip(cx, y + 100.0 * u, "Offline", Color::new(0.12, 0.40, 0.30, 1.0), TEXT);
        let hr = Rect::new(x, y, w, hh);
        if self.profile().is_none() && self.clicked(hr) {
            self.tab = Tab::Accounts;
        }
        y += hh + pad;

        // versions header
        self.tb("Versions", x + 2.0 * u, y + 22.0 * u, 20.0 * u, TEXT);
        if self.loading {
            self.t("loading...", x + w - 90.0 * u, y + 20.0 * u, 14.0 * u, MUTED);
        } else if self.sbutton(Rect::new(x + w - 96.0 * u, y, 96.0 * u, 32.0 * u), "Refresh", SURF2) {
            self.fetch_manifest();
        }
        y += 44.0 * u;

        if !self.manifest_err.is_empty() {
            let err = format!("Could not load list: {}", self.manifest_err);
            for l in self.wrap(&err, w, 14.0 * u).iter().take(4) {
                let s = self.fit(l, w, 14.0 * u, false);
                self.t(&s, x, y + 14.0 * u, 14.0 * u, Color::new(1.0, 0.6, 0.6, 1.0));
                y += 18.0 * u;
            }
            y += pad;
        }

        let versions: Vec<VersionEntry> = match &self.manifest {
            Some(m) => m.versions.clone(),
            None => Vec::new(),
        };
        if versions.is_empty() && !self.loading && self.manifest_err.is_empty() {
            self.t("No versions published yet.", x + 2.0 * u, y + 20.0 * u, 16.0 * u, MUTED);
            y += 40.0 * u;
        }
        for v in versions.iter() {
            let h = 82.0 * u;
            let r = Rect::new(x, y, w, h);
            let sel = self.cfg.selected_version == v.id;
            let border = if sel { ACC } else { BORDER };
            card(r.x, r.y, r.w, r.h, 16.0 * u, if sel { SURF2 } else { SURF }, border, u);
            if sel {
                rrect(r.x + 14.0 * u, r.y + 18.0 * u, 4.0 * u, h - 36.0 * u, 2.0 * u, ACC);
            }
            let tx = x + 30.0 * u;
            let nm = self.fit(&v.name, w - 190.0 * u, 18.0 * u, true);
            self.tb(&nm, tx, y + 31.0 * u, 18.0 * u, TEXT);
            let nt = self.fit(&v.notes, w - 60.0 * u, 13.0 * u, false);
            self.t(&nt, tx, y + 54.0 * u, 13.0 * u, MUTED);
            let (st, bg) = match self.cfg.installed.get(&v.id).copied() {
                Some(rv) if rv >= v.rev => ("INSTALLED", Color::new(0.10, 0.38, 0.28, 1.0)),
                Some(_) => ("UPDATE", Color::new(0.55, 0.36, 0.08, 1.0)),
                None => ("NOT INSTALLED", Color::new(0.24, 0.26, 0.34, 1.0)),
            };
            let bw = self.tw(st, 11.0 * u, true) + 18.0 * u;
            rrect(x + w - bw - 14.0 * u, y + 14.0 * u, bw, 22.0 * u, 11.0 * u, bg);
            self.tc(st, x + w - bw / 2.0 - 14.0 * u, y + 25.0 * u, 11.0 * u, TEXT, true);
            if self.clicked(r) {
                self.cfg.selected_version = v.id.clone();
                self.cfg.save();
            }
            y += h + pad;
        }
        let total = y - start + pad;
        self.set_max(0, total);
    }

    fn footer_play(&mut self) -> Option<Action> {
        let u = self.u;
        let (_, body) = self.regions();
        let fh = 92.0 * u;
        let fy = body.y + body.h - fh;
        draw_rectangle(body.x, fy, body.w, fh, DARK);
        draw_line(body.x, fy, body.x + body.w, fy, 1.0, BORDER);
        self.view = (0.0, screen_height());
        let (x, w) = self.column();

        if let Some((id, i, t, l)) = self.installing.clone() {
            let frac = if t == 0 { 0.0 } else { i as f32 / t as f32 };
            let bar = Rect::new(x, fy + 20.0 * u, w, 26.0 * u);
            rrect(bar.x, bar.y, bar.w, bar.h, 13.0 * u, SURF2);
            if frac > 0.0 {
                rrect(bar.x, bar.y, (bar.w * frac).max(26.0 * u), bar.h, 13.0 * u, ACC);
            }
            self.tc(&format!("Installing {}  {}/{}", id, i, t), x + w / 2.0, bar.y + 13.0 * u, 14.0 * u, WHITE, true);
            let s = self.fit(&l, w, 13.0 * u, false);
            self.t(&s, x, fy + 70.0 * u, 13.0 * u, MUTED);
            return None;
        }

        let sel_id = self.cfg.selected_version.clone();
        let ver: Option<VersionEntry> = match &self.manifest {
            Some(m) => m.versions.iter().find(|v| v.id == sel_id).cloned(),
            None => None,
        };
        let have_profile = !self.cfg.profiles.is_empty();
        // kind: 0 nothing, 1 play, 2 install/update
        let (label, enabled, kind, color) = match &ver {
            None => ("NO VERSION".to_string(), false, 0, ACC),
            Some(v) => match self.cfg.installed.get(&v.id).copied() {
                Some(rv) if rv >= v.rev => {
                    if have_profile {
                        ("PLAY".to_string(), true, 1, ACC)
                    } else {
                        ("ADD AN ACCOUNT FIRST".to_string(), true, 1, ORANGE)
                    }
                }
                Some(_) => ("UPDATE".to_string(), true, 2, BLUE),
                None => ("INSTALL".to_string(), true, 2, BLUE),
            },
        };
        let br = Rect::new(x, fy + 12.0 * u, w, 62.0 * u);
        if self.pbutton(br, &label, color, enabled) {
            if kind == 1 {
                if have_profile {
                    return Some(Action::Launch);
                } else {
                    self.tab = Tab::Accounts;
                }
            } else if let Some(v) = ver {
                let n = v.files.len();
                self.installing = Some((v.id.clone(), 0, n, String::new()));
                spawn_install(self.tx.clone(), v);
            }
        }
        None
    }

    // ------------------------------------------------------------ ACCOUNTS
    fn tab_accounts(&mut self) {
        let u = self.u;
        let (top, bottom) = self.content_range();
        self.view = (top, bottom);
        let (x, w) = self.column();
        let pad = 14.0 * u;
        let start = top + pad - self.scroll[1];
        let mut y = start;

        self.tb("Accounts", x + 2.0 * u, y + 24.0 * u, 24.0 * u, TEXT);
        self.t("Offline profiles - no Microsoft or Mojang login needed.", x + 2.0 * u, y + 46.0 * u, 14.0 * u, MUTED);
        y += 64.0 * u;

        let profs = self.cfg.profiles.clone();
        let mut del: Option<usize> = None;
        let mut sel: Option<usize> = None;
        for (i, p) in profs.iter().enumerate() {
            let h = 78.0 * u;
            let r = Rect::new(x, y, w, h);
            let on = i == self.cfg.selected_profile;
            card(r.x, r.y, r.w, r.h, 16.0 * u, if on { SURF2 } else { SURF }, if on { ACC } else { BORDER }, u);
            let t = self.skin_tex(&p.skin);
            skins::draw_head(&t, x + 16.0 * u, y + 15.0 * u, 48.0 * u);
            let nm = self.fit(&p.name, w - 180.0 * u, 20.0 * u, true);
            self.tb(&nm, x + 78.0 * u, y + 36.0 * u, 20.0 * u, TEXT);
            if on {
                self.chip(x + 78.0 * u, y + 44.0 * u, "SELECTED", Color::new(0.10, 0.38, 0.28, 1.0), TEXT);
            } else {
                self.t("Tap to select", x + 78.0 * u, y + 60.0 * u, 13.0 * u, MUTED);
            }
            let dr = Rect::new(x + w - 62.0 * u, y + 19.0 * u, 44.0 * u, 40.0 * u);
            if self.sbutton(dr, "X", DANGER) {
                del = Some(i);
            } else if self.clicked(r) {
                sel = Some(i);
            }
            y += h + pad;
        }
        if let Some(i) = sel {
            self.cfg.selected_profile = i;
            self.cfg.save();
        }
        if let Some(i) = del {
            self.cfg.profiles.remove(i);
            if self.cfg.selected_profile >= self.cfg.profiles.len() {
                self.cfg.selected_profile = self.cfg.profiles.len().saturating_sub(1);
            }
            self.cfg.save();
        }

        if self.pbutton(Rect::new(x, y, w, 58.0 * u), "+  ADD ACCOUNT", ACC, true) {
            self.osk = Some(Osk {
                text: String::new(),
                shift: false,
                error: String::new(),
                born: self.frame,
            });
        }
        y += 58.0 * u + pad * 2.0;
        let total = y - start + pad;
        self.set_max(1, total);
    }

    // ------------------------------------------------------------ SKINS
    fn skin_items(&self) -> Vec<SkinItem> {
        let mut v: Vec<SkinItem> = Vec::new();
        for (i, p) in skins::BUILTIN.iter().enumerate() {
            let id = if i == 0 { String::new() } else { format!("b:{}", p.id) };
            v.push(SkinItem { id, label: p.name.to_string(), kind: 0, url: String::new() });
        }
        for n in self.local_skins.iter() {
            v.push(SkinItem { id: n.clone(), label: n.replace('_', " "), kind: 1, url: String::new() });
        }
        if let Some(m) = &self.manifest {
            for s in m.skins.iter() {
                if safe_id(&s.name) && !self.local_skins.contains(&s.name) {
                    v.push(SkinItem { id: s.name.clone(), label: s.name.replace('_', " "), kind: 2, url: s.url.clone() });
                }
            }
        }
        v
    }

    fn tab_skins(&mut self) {
        let u = self.u;
        let (top, bottom) = self.content_range();
        self.view = (top, bottom);
        let (x, w) = self.column();
        let pad = 14.0 * u;
        let start = top + pad - self.scroll[2];
        let mut y = start;

        let prof = match self.profile() {
            Some(p) => p,
            None => {
                self.tb("Skins", x + 2.0 * u, y + 24.0 * u, 24.0 * u, TEXT);
                self.t("Add an account first (Accounts tab).", x + 2.0 * u, y + 52.0 * u, 16.0 * u, ORANGE);
                self.set_max(2, 90.0 * u);
                return;
            }
        };

        // preview card
        let ph = 214.0 * u;
        card(x, y, w, ph, 20.0 * u, SURF, BORDER, u);
        draw_circle(x + 110.0 * u, y + ph * 0.55, 80.0 * u, Color::new(0.20, 0.55, 0.90, 0.10));
        let k = 5.0 * u;
        let bob = (self.time * 2.0).sin() * 2.0 * u;
        let t = self.skin_tex(&prof.skin);
        skins::draw_body(&t, x + 110.0 * u - 8.0 * k, y + 24.0 * u + bob, k, self.skin_back);
        draw_circle(x + 110.0 * u, y + ph - 14.0 * u, 26.0 * u, Color::new(0.0, 0.0, 0.0, 0.16));
        let ix = x + 220.0 * u;
        let iw = w - 236.0 * u;
        let cur_label = if prof.skin.is_empty() {
            "Explorer".to_string()
        } else if let Some(r) = prof.skin.strip_prefix("b:") {
            let mut n = r.to_string();
            for p in skins::BUILTIN.iter() {
                if p.id == r {
                    n = p.name.to_string();
                }
            }
            n
        } else {
            prof.skin.replace('_', " ")
        };
        let pn = self.fit(&prof.name, iw, 22.0 * u, true);
        self.tb(&pn, ix, y + 44.0 * u, 22.0 * u, TEXT);
        let sl = self.fit(&format!("Skin: {}", cur_label), iw, 15.0 * u, false);
        self.t(&sl, ix, y + 68.0 * u, 15.0 * u, MUTED);
        let tog = Rect::new(ix, y + 92.0 * u, iw.min(190.0 * u), 40.0 * u);
        let tl = if self.skin_back { "View: BACK" } else { "View: FRONT" };
        if self.sbutton(tog, tl, SURF2) {
            self.skin_back = !self.skin_back;
        }
        self.t("Skins are free. Add your own in", ix, y + 158.0 * u, 12.0 * u, MUTED);
        self.t("launcher/manifest.json on GitHub.", ix, y + 175.0 * u, 12.0 * u, MUTED);
        y += ph + pad;

        // filter chips
        let filters = ["All", "Built-in", "Downloaded", "Online"];
        let mut cx = x;
        for (i, f) in filters.iter().enumerate() {
            let on = self.skin_filter == i;
            let cw = self.tw(f, 14.0 * u, true) + 26.0 * u;
            let r = Rect::new(cx, y, cw, 32.0 * u);
            rrect(r.x, r.y, r.w, r.h, 16.0 * u, if on { ACC } else { SURF2 });
            self.tc(f, r.x + r.w / 2.0, r.y + r.h / 2.0, 14.0 * u, if on { DARK } else { TEXT }, true);
            if self.clicked(r) {
                self.skin_filter = i;
            }
            cx += cw + 8.0 * u;
        }
        y += 32.0 * u + pad;

        // grid
        let filter = self.skin_filter;
        let items: Vec<SkinItem> = self
            .skin_items()
            .into_iter()
            .filter(|s| match filter {
                1 => s.kind == 0,
                2 => s.kind == 1,
                3 => s.kind == 2,
                _ => true,
            })
            .collect();
        let cols: usize = if self.portrait { 3 } else { 4 };
        let gap = 10.0 * u;
        let cwid = (w - gap * (cols as f32 - 1.0)) / cols as f32;
        let ch = 152.0 * u;
        let kk = 2.4 * u;
        if items.is_empty() {
            self.t("Nothing here yet.", x + 2.0 * u, y + 20.0 * u, 16.0 * u, MUTED);
            y += 40.0 * u;
        }
        for (idx, it) in items.iter().enumerate() {
            let col = (idx % cols) as f32;
            let row = (idx / cols) as f32;
            let r = Rect::new(x + col * (cwid + gap), y + row * (ch + gap), cwid, ch);
            let on = prof.skin == it.id;
            card(r.x, r.y, r.w, r.h, 14.0 * u, if on { SURF2 } else { SURF }, if on { ACC } else { BORDER }, u);
            if it.kind != 2 {
                let tx = self.skin_tex(&it.id);
                skins::draw_body(&tx, r.x + (r.w - 16.0 * kk) / 2.0, r.y + 12.0 * u, kk, false);
            } else {
                self.tc("GET", r.x + r.w / 2.0, r.y + 50.0 * u, 24.0 * u, ORANGE, true);
            }
            let lab = self.fit(&it.label, r.w - 12.0 * u, 14.0 * u, true);
            self.tc(&lab, r.x + r.w / 2.0, r.y + ch - 26.0 * u, 14.0 * u, TEXT, true);
            let sub = match it.kind {
                0 => "built-in",
                1 => "downloaded",
                _ => "online",
            };
            self.tc(sub, r.x + r.w / 2.0, r.y + ch - 10.0 * u, 11.0 * u, MUTED, false);
            if self.clicked(r) {
                if it.kind != 2 {
                    self.set_skin(&it.id);
                } else if self.dl_skin.is_none() {
                    self.dl_skin = Some(it.id.clone());
                    spawn_skin(self.tx.clone(), it.id.clone(), it.url.clone());
                    self.say(format!("Downloading {}...", it.label));
                }
            }
        }
        let rows = ((items.len() + cols - 1) / cols) as f32;
        y += rows * (ch + gap);
        let total = y - start + pad;
        self.set_max(2, total);
    }

    // ------------------------------------------------------------ ABOUT
    fn tab_about(&mut self) {
        let u = self.u;
        let (top, bottom) = self.content_range();
        self.view = (top, bottom);
        let (x, w) = self.column();
        let pad = 14.0 * u;
        let start = top + pad - self.scroll[3];
        let mut y = start;

        self.tb("About", x + 2.0 * u, y + 24.0 * u, 24.0 * u, TEXT);
        y += 44.0 * u;

        let info: Vec<(&str, String)> = vec![
            ("Accounts", "Offline only. No Microsoft/Mojang login. Any name, 3-16 characters.".to_string()),
            ("Skins", "Free and original. Add 64x32 or 64x64 PNG files in launcher/manifest.json.".to_string()),
            ("Game files", format!("Downloaded from github.com/{}", REPO)),
            ("Data folder", data_dir().display().to_string()),
            ("Package", PACKAGE.to_string()),
        ];
        for (k, v) in info.iter() {
            let lines = self.wrap(v, w - 32.0 * u, 14.0 * u);
            let h = (38.0 + lines.len() as f32 * 19.0 + 12.0) * u;
            card(x, y, w, h, 14.0 * u, SURF, BORDER, u);
            self.tb(k, x + 16.0 * u, y + 26.0 * u, 16.0 * u, ACC);
            for (i, l) in lines.iter().enumerate() {
                let s = self.fit(l, w - 32.0 * u, 14.0 * u, false);
                self.t(&s, x + 16.0 * u, y + (48.0 + i as f32 * 19.0) * u, 14.0 * u, TEXT);
            }
            y += h + 10.0 * u;
        }
        y += 4.0 * u;
        if self.pbutton(Rect::new(x, y, w, 54.0 * u), "CHECK FOR UPDATES", BLUE, true) {
            self.fetch_manifest();
            self.say("Checking for updates...".to_string());
        }
        y += 54.0 * u + pad * 2.0;
        let total = y - start + pad;
        self.set_max(3, total);
    }

    // ------------------------------------------------------------ on-screen keyboard
    fn draw_osk(&mut self) {
        let mut osk = match self.osk.take() {
            Some(o) => o,
            None => return,
        };
        let u = self.u;
        let sw = screen_width();
        let sh = screen_height();
        let live = self.frame > osk.born;
        self.blocked = !live;
        self.view = (0.0, sh);

        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.62));
        let kh = 46.0 * u;
        let gap = 6.0 * u;
        let pad = 12.0 * u;
        let panel_h = 134.0 * u + 5.0 * (kh + gap);
        let py = sh - panel_h;
        let panel_w = if self.portrait { sw } else { (sw * 0.62).min(760.0 * u) };
        let px = (sw - panel_w) / 2.0;
        rrect(px, py, panel_w, panel_h + 30.0 * u, 22.0 * u, SURF);
        let w = panel_w - 2.0 * pad;
        let x = px + pad;

        self.tb("New offline account", x, py + 30.0 * u, 18.0 * u, TEXT);
        self.t("Username: 3-16 letters, digits or _", x, py + 50.0 * u, 13.0 * u, MUTED);
        let fr = Rect::new(x, py + 60.0 * u, w, 48.0 * u);
        rrect(fr.x - 2.0, fr.y - 2.0, fr.w + 4.0, fr.h + 4.0, 14.0 * u, ACC);
        rrect(fr.x, fr.y, fr.w, fr.h, 13.0 * u, DARK);
        let blink = ((get_time() * 2.0) as i64) % 2 == 0;
        let shown = format!("{}{}", osk.text, if blink { "|" } else { " " });
        self.tb(&shown, x + 14.0 * u, py + 94.0 * u, 26.0 * u, TEXT);
        if !osk.error.is_empty() {
            self.t(&osk.error, x, py + 124.0 * u, 14.0 * u, Color::new(1.0, 0.55, 0.55, 1.0));
        }

        while let Some(ch) = get_char_pressed() {
            if (ch.is_ascii_alphanumeric() || ch == '_') && osk.text.len() < 16 {
                osk.text.push(ch);
                osk.error.clear();
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            osk.text.pop();
        }
        let mut submit = is_key_pressed(KeyCode::Enter);
        let mut cancel = false;

        let kw = (w - 9.0 * gap) / 10.0;
        let mut ky = py + 134.0 * u;
        let rows = ["1234567890", "qwertyuiop", "asdfghjkl"];
        for row in rows.iter() {
            let n = row.chars().count() as f32;
            let rw = n * kw + (n - 1.0) * gap;
            let mut kx = x + (w - rw) / 2.0;
            for ch in row.chars() {
                let c = if osk.shift { ch.to_ascii_uppercase() } else { ch };
                if self.sbutton(Rect::new(kx, ky, kw, kh), &c.to_string(), SURF2) && osk.text.len() < 16 {
                    osk.text.push(c);
                    osk.error.clear();
                }
                kx += kw + gap;
            }
            ky += kh + gap;
        }

        let sb = kw * 1.5;
        let rw = 7.0 * kw + 6.0 * gap + 2.0 * (sb + gap);
        let mut kx = x + (w - rw) / 2.0;
        let shift_col = if osk.shift { ACC } else { SURF2 };
        if self.sbutton(Rect::new(kx, ky, sb, kh), "Aa", shift_col) {
            osk.shift = !osk.shift;
        }
        kx += sb + gap;
        for ch in "zxcvbnm".chars() {
            let c = if osk.shift { ch.to_ascii_uppercase() } else { ch };
            if self.sbutton(Rect::new(kx, ky, kw, kh), &c.to_string(), SURF2) && osk.text.len() < 16 {
                osk.text.push(c);
                osk.error.clear();
            }
            kx += kw + gap;
        }
        if self.sbutton(Rect::new(kx, ky, sb, kh), "<-", DANGER) {
            osk.text.pop();
        }
        ky += kh + gap;

        let cancel_w = w * 0.3;
        let us_w = w * 0.2;
        let ok_w = w - cancel_w - us_w - 2.0 * gap;
        if self.sbutton(Rect::new(x, ky, cancel_w, kh), "Cancel", SURF2) {
            cancel = true;
        }
        if self.sbutton(Rect::new(x + cancel_w + gap, ky, us_w, kh), "_", SURF2) && osk.text.len() < 16 {
            osk.text.push('_');
            osk.error.clear();
        }
        if self.pbutton(Rect::new(x + cancel_w + us_w + 2.0 * gap, ky, ok_w, kh), "ADD", ACC, true) {
            submit = true;
        }

        if submit && !cancel {
            match valid_name(&osk.text) {
                Err(e) => {
                    osk.error = e;
                }
                Ok(()) => {
                    let dup = self
                        .cfg
                        .profiles
                        .iter()
                        .any(|p| p.name.eq_ignore_ascii_case(&osk.text));
                    if dup {
                        osk.error = "That name is already used".to_string();
                    } else {
                        let n = osk.text.clone();
                        self.add_profile(n);
                        cancel = true;
                    }
                }
            }
        }
        if !cancel {
            self.osk = Some(osk);
        }
        self.blocked = false;
    }

    // ------------------------------------------------------------ frame
    fn frame(&mut self) -> Option<Action> {
        self.pointer();
        if self.frame == 15 {
            self.fetch_manifest();
        }
        self.poll();
        self.blocked = self.osk.is_some();
        self.background();
        match self.tab {
            Tab::Play => self.tab_play(),
            Tab::Accounts => self.tab_accounts(),
            Tab::Skins => self.tab_skins(),
            Tab::About => self.tab_about(),
        }
        let mut action = None;
        if self.tab == Tab::Play {
            action = self.footer_play();
        }
        self.chrome();
        self.draw_osk();
        action
    }

    async fn launch(&mut self) {
        let prof = match self.profile() {
            Some(p) => p,
            None => return,
        };
        let vid = self.cfg.selected_version.clone();
        let dd = data_dir();
        let skin_path = if prof.skin.is_empty() || prof.skin.starts_with("b:") {
            None
        } else {
            let p = skin_dir().join(format!("{}.png", prof.skin));
            if p.exists() {
                Some(p)
            } else {
                None
            }
        };
        let s = Session {
            username: prof.name.clone(),
            skin_path,
            version: vid.clone(),
            data_dir: dd.clone(),
            version_dir: dd.join("versions").join(&vid),
        };
        if let Ok(mut g) = SESSION.lock() {
            *g = Some(s);
        }
        let _ = fs::create_dir_all(&dd);
        let _ = fs::remove_file(dd.join("crash.log"));
        let _ = fs::write(dd.join("running.marker"), "1");
        if vid.starts_with("craft") {
            craft::run().await;
        } else {
            game::run().await;
        }
        let _ = fs::remove_file(dd.join("running.marker"));
        set_default_camera();
        self.say("Back in launcher".to_string());
    }
}

fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("{}", info);
        eprintln!("{}", msg);
        let d = data_dir();
        let _ = fs::create_dir_all(&d);
        let _ = fs::write(d.join("crash.log"), msg);
    }));
}

fn window_conf() -> Conf {
    Conf {
        window_title: "Legacy Craft Launcher".to_string(),
        window_width: 1000,
        window_height: 640,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    install_panic_hook();
    clear_background(BG_TOP);
    draw_text("Legacy Craft", 40.0, 120.0, 48.0, TEXT);
    draw_text("Starting...", 40.0, 170.0, 28.0, MUTED);
    next_frame().await;
    let mut app = App::new();
    loop {
        let action = app.frame();
        next_frame().await;
        if let Some(Action::Launch) = action {
            app.launch().await;
        }
    }
}
