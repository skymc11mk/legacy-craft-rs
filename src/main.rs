// Legacy Craft Launcher
// - offline accounts (no Microsoft/Mojang login)
// - open skins (downloaded from our own GitHub repo)
// - downloads game packs from GitHub, then starts the game (src/game.rs)
mod craft;
mod game;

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
const COL_W: f32 = 480.0;

const BG: Color = Color::new(0.07, 0.08, 0.10, 1.0);
const HEADER: Color = Color::new(0.10, 0.11, 0.14, 1.0);
const PANEL: Color = Color::new(0.14, 0.16, 0.19, 1.0);
const PANEL2: Color = Color::new(0.20, 0.22, 0.26, 1.0);
const ACCENT: Color = Color::new(0.30, 0.69, 0.31, 1.0);
const DANGER: Color = Color::new(0.80, 0.25, 0.25, 1.0);
const ORANGE: Color = Color::new(0.95, 0.60, 0.15, 1.0);
const MUTED: Color = Color::new(0.62, 0.66, 0.72, 1.0);
const TEXT: Color = Color::new(0.95, 0.96, 0.97, 1.0);

// ---------------------------------------------------------------- session
// The game can read this: crate::current_session()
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

// ---------------------------------------------------------------- drawing helpers
fn lighten(c: Color, k: f32) -> Color {
    Color::new((c.r * k).min(1.0), (c.g * k).min(1.0), (c.b * k).min(1.0), c.a)
}

fn txt(s: &str, x: f32, y: f32, size: f32, c: Color) {
    draw_text(s, x, y, size, c);
}

fn txt_c(s: &str, cx: f32, cy: f32, size: f32, c: Color) {
    let d = measure_text(s, None, size as u16, 1.0);
    draw_text(s, cx - d.width / 2.0, cy + size * 0.32, size, c);
}

fn fit(s: &str, max_w: f32, size: f32) -> String {
    if measure_text(s, None, size as u16, 1.0).width <= max_w {
        return s.to_string();
    }
    let mut out = String::new();
    for ch in s.chars() {
        let mut t = out.clone();
        t.push(ch);
        t.push_str("..");
        if measure_text(&t, None, size as u16, 1.0).width > max_w {
            break;
        }
        out.push(ch);
    }
    out.push_str("..");
    out
}

fn wrap(s: &str, max_w: f32, size: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in s.lines() {
        let mut cur = String::new();
        for word in raw.split_whitespace() {
            let t = if cur.is_empty() {
                word.to_string()
            } else {
                format!("{} {}", cur, word)
            };
            if measure_text(&t, None, size as u16, 1.0).width > max_w && !cur.is_empty() {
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

fn fill(img: &mut Image, x: u32, y: u32, w: u32, h: u32, c: Color) {
    for j in y..(y + h) {
        for i in x..(x + w) {
            img.set_pixel(i, j, c);
        }
    }
}

fn make_default_skin() -> Texture2D {
    let mut img = Image::gen_image_color(64, 32, Color::new(0.0, 0.0, 0.0, 0.0));
    let skin = Color::new(0.78, 0.58, 0.45, 1.0);
    let hair = Color::new(0.25, 0.16, 0.09, 1.0);
    let shirt = Color::new(0.0, 0.67, 0.67, 1.0);
    let pants = Color::new(0.20, 0.20, 0.62, 1.0);
    let shoe = Color::new(0.30, 0.30, 0.30, 1.0);
    let eye = Color::new(0.35, 0.30, 0.60, 1.0);
    fill(&mut img, 8, 8, 8, 8, skin);
    fill(&mut img, 8, 8, 8, 2, hair);
    fill(&mut img, 9, 12, 2, 1, eye);
    fill(&mut img, 13, 12, 2, 1, eye);
    fill(&mut img, 20, 20, 8, 12, shirt);
    fill(&mut img, 44, 20, 4, 12, shirt);
    fill(&mut img, 44, 29, 4, 3, skin);
    fill(&mut img, 4, 20, 4, 12, pants);
    fill(&mut img, 4, 29, 4, 3, shoe);
    let t = Texture2D::from_image(&img);
    t.set_filter(FilterMode::Nearest);
    t
}

fn draw_head(tex: &Texture2D, x: f32, y: f32, s: f32) {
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

fn draw_body(tex: &Texture2D, x: f32, y: f32, k: f32) {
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
    part(8.0, 8.0, 8.0, 8.0, 4.0, 0.0, false);
    part(20.0, 20.0, 8.0, 12.0, 4.0, 8.0, false);
    part(44.0, 20.0, 4.0, 12.0, 0.0, 8.0, false);
    part(44.0, 20.0, 4.0, 12.0, 12.0, 8.0, true);
    part(4.0, 20.0, 4.0, 12.0, 4.0, 20.0, false);
    part(4.0, 20.0, 4.0, 12.0, 8.0, 20.0, true);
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
    textures: HashMap<String, Texture2D>,
    default_skin: Texture2D,
    local_skins: Vec<String>,
    osk: Option<Osk>,
    crash: Option<String>,
    u: f32,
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
            textures: HashMap::new(),
            default_skin: make_default_skin(),
            local_skins: Vec::new(),
            osk: None,
            crash,
            u: 1.0,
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

    fn skin_tex(&mut self, name: &str) -> Texture2D {
        if name.is_empty() {
            return self.default_skin.clone();
        }
        if let Some(t) = self.textures.get(name) {
            return t.clone();
        }
        let path = skin_dir().join(format!("{}.png", name));
        match fs::read(&path) {
            Ok(b) => {
                if valid_png(&b) {
                    let t = Texture2D::from_file_with_format(&b, None);
                    t.set_filter(FilterMode::Nearest);
                    self.textures.insert(name.to_string(), t.clone());
                    t
                } else {
                    let _ = fs::remove_file(&path);
                    self.default_skin.clone()
                }
            }
            Err(_) => self.default_skin.clone(),
        }
    }

    fn set_skin(&mut self, name: &str) {
        let idx = self.cfg.selected_profile;
        if let Some(p) = self.cfg.profiles.get_mut(idx) {
            p.skin = name.to_string();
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

    // ------------------------------------------------------------ input
    fn content_range(&self) -> (f32, f32) {
        let u = self.u;
        let top = 60.0 * u;
        let mut bottom = screen_height() - 58.0 * u;
        if self.tab == Tab::Play {
            bottom -= 92.0 * u;
        }
        (top, bottom)
    }

    fn pointer(&mut self) {
        self.frame += 1;
        self.u = (screen_width().min(screen_height() * 0.62) / COL_W).max(0.5);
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
        let mx_s = self.max_scroll[i].max(0.0);
        self.scroll[i] = self.scroll[i].max(0.0).min(mx_s);
    }

    fn clicked(&self, r: Rect) -> bool {
        !self.blocked
            && self.released
            && self.drag < 14.0 * self.u
            && r.contains(self.press)
            && self.press.y >= self.view.0
            && self.press.y <= self.view.1
    }

    fn button(&self, r: Rect, label: &str, bg: Color, enabled: bool) -> bool {
        let hot = enabled
            && !self.blocked
            && self.down
            && r.contains(self.press)
            && r.contains(self.mouse)
            && self.drag < 14.0 * self.u;
        let base = if enabled {
            bg
        } else {
            Color::new(0.25, 0.26, 0.28, 1.0)
        };
        let c = if hot { lighten(base, 1.25) } else { base };
        draw_rectangle(r.x, r.y, r.w, r.h, c);
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, Color::new(0.0, 0.0, 0.0, 0.35));
        let size = (r.h * 0.42).min(30.0 * self.u);
        let fg = if enabled { WHITE } else { MUTED };
        txt_c(label, r.x + r.w / 2.0, r.y + r.h / 2.0, size, fg);
        enabled && self.clicked(r)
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

    // ------------------------------------------------------------ tabs
    fn tab_play(&mut self) {
        let u = self.u;
        let (top, bottom) = self.content_range();
        self.view = (top, bottom);
        let x0 = (screen_width() - COL_W * u) / 2.0;
        let pad = 10.0 * u;
        let x = x0 + pad;
        let w = COL_W * u - 2.0 * pad;
        let start = top + pad - self.scroll[0];
        let mut y = start;

        if let Some(c) = self.crash.clone() {
            let lines = wrap(&c, w - 20.0 * u, 15.0 * u);
            let shown = lines.len().min(9);
            let h = (44.0 + shown as f32 * 18.0 + 52.0) * u;
            draw_rectangle(x, y, w, h, Color::new(0.28, 0.10, 0.10, 1.0));
            txt(
                "Last session crashed:",
                x + 10.0 * u,
                y + 26.0 * u,
                20.0 * u,
                Color::new(1.0, 0.6, 0.6, 1.0),
            );
            for (i, l) in lines.iter().take(shown).enumerate() {
                txt(
                    &fit(l, w - 20.0 * u, 15.0 * u),
                    x + 10.0 * u,
                    y + (48.0 + i as f32 * 18.0) * u,
                    15.0 * u,
                    TEXT,
                );
            }
            let br = Rect::new(x + w - 120.0 * u, y + h - 46.0 * u, 110.0 * u, 38.0 * u);
            if self.button(br, "Dismiss", DANGER, true) {
                self.crash = None;
                let _ = fs::remove_file(data_dir().join("crash.log"));
            }
            y += h + pad;
        }

        // account card
        let h = 72.0 * u;
        let r = Rect::new(x, y, w, h);
        draw_rectangle(r.x, r.y, r.w, r.h, PANEL);
        match self.profile() {
            Some(p) => {
                let t = self.skin_tex(&p.skin);
                draw_head(&t, x + 12.0 * u, y + 12.0 * u, 48.0 * u);
                txt(&fit(&p.name, w - 90.0 * u, 28.0 * u), x + 74.0 * u, y + 34.0 * u, 28.0 * u, TEXT);
                txt("Offline account - tap to switch", x + 74.0 * u, y + 57.0 * u, 16.0 * u, MUTED);
            }
            None => {
                txt("No account yet", x + 14.0 * u, y + 32.0 * u, 26.0 * u, TEXT);
                txt("Tap here to add one", x + 14.0 * u, y + 57.0 * u, 16.0 * u, ORANGE);
            }
        }
        if self.clicked(r) {
            self.tab = Tab::Accounts;
        }
        y += h + pad;

        // versions header
        txt("Versions", x, y + 22.0 * u, 24.0 * u, TEXT);
        if self.loading {
            txt("loading...", x + w - 100.0 * u, y + 22.0 * u, 18.0 * u, MUTED);
        } else if self.button(Rect::new(x + w - 90.0 * u, y, 90.0 * u, 32.0 * u), "Refresh", PANEL2, true) {
            self.fetch_manifest();
        }
        y += 40.0 * u;

        if !self.manifest_err.is_empty() {
            let err = self.manifest_err.clone();
            for l in wrap(&format!("Could not load list: {}", err), w, 15.0 * u).iter().take(4) {
                txt(&fit(l, w, 15.0 * u), x, y + 14.0 * u, 15.0 * u, Color::new(1.0, 0.6, 0.6, 1.0));
                y += 18.0 * u;
            }
            y += pad;
        }

        let versions: Vec<VersionEntry> = match &self.manifest {
            Some(m) => m.versions.clone(),
            None => Vec::new(),
        };
        if versions.is_empty() && !self.loading && self.manifest_err.is_empty() {
            txt("No versions published yet.", x, y + 20.0 * u, 18.0 * u, MUTED);
            y += 36.0 * u;
        }
        for v in versions.iter() {
            let h = 84.0 * u;
            let r = Rect::new(x, y, w, h);
            let sel = self.cfg.selected_version == v.id;
            draw_rectangle(r.x, r.y, r.w, r.h, PANEL);
            if sel {
                draw_rectangle_lines(r.x, r.y, r.w, r.h, 3.0, ACCENT);
            }
            txt(&fit(&v.name, w - 28.0 * u, 26.0 * u), x + 14.0 * u, y + 32.0 * u, 26.0 * u, TEXT);
            let (st, col) = match self.cfg.installed.get(&v.id).copied() {
                Some(rv) if rv >= v.rev => ("Installed", ACCENT),
                Some(_) => ("Update available", ORANGE),
                None => ("Not installed", MUTED),
            };
            txt(st, x + 14.0 * u, y + 58.0 * u, 18.0 * u, col);
            txt(&fit(&v.notes, w - 28.0 * u, 15.0 * u), x + 14.0 * u, y + 76.0 * u, 15.0 * u, MUTED);
            if sel {
                txt("SELECTED", x + w - 100.0 * u, y + 58.0 * u, 16.0 * u, ACCENT);
            }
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
        let sw = screen_width();
        let sh = screen_height();
        let fb = 92.0 * u;
        let y = sh - 58.0 * u - fb;
        draw_rectangle(0.0, y, sw, fb, HEADER);
        self.view = (0.0, sh);
        let x0 = (sw - COL_W * u) / 2.0;
        let w = COL_W * u - 20.0 * u;
        let x = x0 + 10.0 * u;

        if let Some((id, i, t, l)) = self.installing.clone() {
            let frac = if t == 0 { 0.0 } else { i as f32 / t as f32 };
            draw_rectangle(x, y + 16.0 * u, w, 26.0 * u, PANEL2);
            draw_rectangle(x, y + 16.0 * u, w * frac, 26.0 * u, ACCENT);
            txt_c(&format!("Installing {}  {}/{}", id, i, t), x + w / 2.0, y + 29.0 * u, 17.0 * u, WHITE);
            txt(&fit(&l, w, 15.0 * u), x, y + 64.0 * u, 15.0 * u, MUTED);
            return None;
        }

        let sel_id = self.cfg.selected_version.clone();
        let ver: Option<VersionEntry> = match &self.manifest {
            Some(m) => m.versions.iter().find(|v| v.id == sel_id).cloned(),
            None => None,
        };
        let have_profile = !self.cfg.profiles.is_empty();
        // kind: 0 = nothing, 1 = play, 2 = install/update
        let (label, enabled, kind) = match &ver {
            None => ("NO VERSION".to_string(), false, 0),
            Some(v) => match self.cfg.installed.get(&v.id).copied() {
                Some(rv) if rv >= v.rev => {
                    if have_profile {
                        ("PLAY".to_string(), true, 1)
                    } else {
                        ("ADD AN ACCOUNT FIRST".to_string(), true, 1)
                    }
                }
                Some(_) => ("UPDATE".to_string(), true, 2),
                None => ("INSTALL".to_string(), true, 2),
            },
        };
        let br = Rect::new(x, y + 12.0 * u, w, 66.0 * u);
        if self.button(br, &label, ACCENT, enabled) {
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

    fn tab_accounts(&mut self) {
        let u = self.u;
        let (top, bottom) = self.content_range();
        self.view = (top, bottom);
        let x0 = (screen_width() - COL_W * u) / 2.0;
        let pad = 10.0 * u;
        let x = x0 + pad;
        let w = COL_W * u - 2.0 * pad;
        let start = top + pad - self.scroll[1];
        let mut y = start;

        txt("Offline accounts - no Microsoft login needed.", x, y + 16.0 * u, 16.0 * u, MUTED);
        y += 30.0 * u;

        let profs = self.cfg.profiles.clone();
        let mut del: Option<usize> = None;
        let mut sel: Option<usize> = None;
        for (i, p) in profs.iter().enumerate() {
            let h = 72.0 * u;
            let r = Rect::new(x, y, w, h);
            draw_rectangle(r.x, r.y, r.w, r.h, PANEL);
            if i == self.cfg.selected_profile {
                draw_rectangle_lines(r.x, r.y, r.w, r.h, 3.0, ACCENT);
            }
            let t = self.skin_tex(&p.skin);
            draw_head(&t, x + 12.0 * u, y + 12.0 * u, 48.0 * u);
            txt(&fit(&p.name, w - 160.0 * u, 28.0 * u), x + 74.0 * u, y + 34.0 * u, 28.0 * u, TEXT);
            let sub = if i == self.cfg.selected_profile { "Selected" } else { "Tap to select" };
            let subc = if i == self.cfg.selected_profile { ACCENT } else { MUTED };
            txt(sub, x + 74.0 * u, y + 57.0 * u, 16.0 * u, subc);
            let dr = Rect::new(x + w - 60.0 * u, y + 16.0 * u, 46.0 * u, 40.0 * u);
            if self.button(dr, "X", DANGER, true) {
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

        if self.button(Rect::new(x, y, w, 60.0 * u), "+ ADD ACCOUNT", ACCENT, true) {
            self.osk = Some(Osk {
                text: String::new(),
                shift: false,
                error: String::new(),
                born: self.frame,
            });
        }
        y += 60.0 * u + pad;
        let total = y - start + pad;
        self.set_max(1, total);
    }

    fn tab_skins(&mut self) {
        let u = self.u;
        let (top, bottom) = self.content_range();
        self.view = (top, bottom);
        let x0 = (screen_width() - COL_W * u) / 2.0;
        let pad = 10.0 * u;
        let x = x0 + pad;
        let w = COL_W * u - 2.0 * pad;
        let start = top + pad - self.scroll[2];
        let mut y = start;

        let prof = match self.profile() {
            Some(p) => p,
            None => {
                txt("Add an account first (ACCOUNTS tab).", x, y + 24.0 * u, 20.0 * u, ORANGE);
                self.set_max(2, 60.0 * u);
                return;
            }
        };

        txt(&format!("Skin for {}", prof.name), x, y + 22.0 * u, 22.0 * u, TEXT);
        y += 34.0 * u;
        let k = 5.0 * u;
        let t = self.skin_tex(&prof.skin);
        let bx = x + (w - 16.0 * k) / 2.0;
        draw_rectangle(x, y, w, 32.0 * k + 16.0 * u, PANEL);
        draw_body(&t, bx, y + 8.0 * u, k);
        y += 32.0 * k + 16.0 * u + pad;

        txt("Pick a skin (free - tap to use)", x, y + 18.0 * u, 18.0 * u, MUTED);
        y += 30.0 * u;

        // name, is_local, url
        let mut entries: Vec<(String, bool, String)> = vec![(String::new(), true, String::new())];
        for n in self.local_skins.iter() {
            entries.push((n.clone(), true, String::new()));
        }
        if let Some(m) = &self.manifest {
            for s in m.skins.iter() {
                if safe_id(&s.name) && !self.local_skins.contains(&s.name) {
                    entries.push((s.name.clone(), false, s.url.clone()));
                }
            }
        }

        let gap = 8.0 * u;
        let cwid = (w - gap * 2.0) / 3.0;
        let ch = 150.0 * u;
        let kk = 2.4 * u;
        for (idx, (name, local, url)) in entries.iter().enumerate() {
            let col = (idx % 3) as f32;
            let row = (idx / 3) as f32;
            let r = Rect::new(x + col * (cwid + gap), y + row * (ch + gap), cwid, ch);
            draw_rectangle(r.x, r.y, r.w, r.h, PANEL);
            if prof.skin == *name {
                draw_rectangle_lines(r.x, r.y, r.w, r.h, 3.0, ACCENT);
            }
            if *local {
                let tx = self.skin_tex(name);
                draw_body(&tx, r.x + (r.w - 16.0 * kk) / 2.0, r.y + 10.0 * u, kk);
            } else {
                txt_c("GET", r.x + r.w / 2.0, r.y + 50.0 * u, 26.0 * u, ORANGE);
            }
            let label = if name.is_empty() { "Default" } else { name.as_str() };
            txt_c(&fit(label, r.w - 8.0 * u, 16.0 * u), r.x + r.w / 2.0, r.y + ch - 18.0 * u, 16.0 * u, TEXT);
            if self.clicked(r) {
                if *local {
                    self.set_skin(name);
                } else if self.dl_skin.is_none() {
                    self.dl_skin = Some(name.clone());
                    spawn_skin(self.tx.clone(), name.clone(), url.clone());
                    self.say(format!("Downloading {}...", name));
                }
            }
        }
        let rows = ((entries.len() + 2) / 3) as f32;
        y += rows * (ch + gap);
        let total = y - start + pad;
        self.set_max(2, total);
    }

    fn tab_about(&mut self) {
        let u = self.u;
        let (top, bottom) = self.content_range();
        self.view = (top, bottom);
        let x0 = (screen_width() - COL_W * u) / 2.0;
        let pad = 10.0 * u;
        let x = x0 + pad;
        let w = COL_W * u - 2.0 * pad;
        let start = top + pad - self.scroll[3];
        let mut y = start;

        let info: Vec<(&str, String)> = vec![
            ("Accounts", "Offline only. No Microsoft/Mojang login. Any name, 3-16 characters.".to_string()),
            ("Skins", "Free. Add 64x32 or 64x64 PNG files to the skins list in launcher/manifest.json.".to_string()),
            ("Game files", format!("Downloaded from github.com/{}", REPO)),
            ("Data folder", data_dir().display().to_string()),
            ("Manifest", MANIFEST_URL.to_string()),
            ("Package", PACKAGE.to_string()),
        ];
        for (k, v) in info.iter() {
            txt(k, x, y + 20.0 * u, 20.0 * u, ACCENT);
            y += 26.0 * u;
            for l in wrap(v, w, 16.0 * u).iter() {
                txt(&fit(l, w, 16.0 * u), x, y + 14.0 * u, 16.0 * u, TEXT);
                y += 20.0 * u;
            }
            y += 10.0 * u;
        }
        if self.button(Rect::new(x, y, w, 54.0 * u), "CHECK FOR UPDATES", PANEL2, true) {
            self.fetch_manifest();
        }
        y += 54.0 * u + pad;
        let total = y - start + pad;
        self.set_max(3, total);
    }

    // ------------------------------------------------------------ chrome
    fn chrome(&mut self) {
        let u = self.u;
        let sw = screen_width();
        let sh = screen_height();
        self.view = (0.0, sh);
        draw_rectangle(0.0, 0.0, sw, 60.0 * u, HEADER);
        txt_c("LEGACY CRAFT", sw / 2.0, 24.0 * u, 30.0 * u, TEXT);
        txt_c("launcher", sw / 2.0, 46.0 * u, 15.0 * u, MUTED);

        let tb = 58.0 * u;
        let ty = sh - tb;
        draw_rectangle(0.0, ty, sw, tb, HEADER);
        let x0 = (sw - COL_W * u) / 2.0;
        let tw = COL_W * u / 4.0;
        let tabs = [
            (Tab::Play, "PLAY"),
            (Tab::Accounts, "ACCOUNTS"),
            (Tab::Skins, "SKINS"),
            (Tab::About, "ABOUT"),
        ];
        for (i, (t, name)) in tabs.iter().enumerate() {
            let r = Rect::new(x0 + i as f32 * tw, ty, tw, tb);
            let on = self.tab == *t;
            if on {
                draw_rectangle(r.x, r.y, r.w, 4.0 * u, ACCENT);
            }
            let c = if on { TEXT } else { MUTED };
            txt_c(name, r.x + r.w / 2.0, r.y + tb / 2.0, 17.0 * u, c);
            if self.clicked(r) {
                self.tab = *t;
            }
        }

        if let Some((msg, t0)) = self.toast.clone() {
            if get_time() - t0 < 3.0 {
                let w = (COL_W * u - 20.0 * u).min(sw - 20.0 * u);
                let bx = (sw - w) / 2.0;
                let by = ty - 96.0 * u - 44.0 * u;
                draw_rectangle(bx, by, w, 36.0 * u, Color::new(0.0, 0.0, 0.0, 0.85));
                txt_c(&fit(&msg, w - 16.0 * u, 16.0 * u), sw / 2.0, by + 18.0 * u, 16.0 * u, WHITE);
            } else {
                self.toast = None;
            }
        }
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

        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.6));
        let kh = 48.0 * u;
        let gap = 6.0 * u;
        let pad = 10.0 * u;
        let panel_h = 116.0 * u + 5.0 * (kh + gap) + pad;
        let py = sh - panel_h;
        draw_rectangle(0.0, py, sw, panel_h, PANEL);
        let x0 = (sw - COL_W * u) / 2.0;
        let w = COL_W * u - 2.0 * pad;
        let x = x0 + pad;

        txt("New offline account - username (3-16)", x, py + 28.0 * u, 18.0 * u, MUTED);
        let fr = Rect::new(x, py + 40.0 * u, w, 50.0 * u);
        draw_rectangle(fr.x, fr.y, fr.w, fr.h, BG);
        draw_rectangle_lines(fr.x, fr.y, fr.w, fr.h, 2.0, ACCENT);
        let blink = ((get_time() * 2.0) as i64) % 2 == 0;
        let shown = format!("{}{}", osk.text, if blink { "|" } else { " " });
        txt(&shown, x + 12.0 * u, py + 74.0 * u, 30.0 * u, TEXT);
        if !osk.error.is_empty() {
            txt(&osk.error, x, py + 108.0 * u, 16.0 * u, Color::new(1.0, 0.5, 0.5, 1.0));
        }

        // physical keyboard support (desktop)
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
        let mut ky = py + 116.0 * u;
        let rows = ["1234567890", "qwertyuiop", "asdfghjkl"];
        for row in rows.iter() {
            let n = row.chars().count() as f32;
            let rw = n * kw + (n - 1.0) * gap;
            let mut kx = x + (w - rw) / 2.0;
            for ch in row.chars() {
                let c = if osk.shift { ch.to_ascii_uppercase() } else { ch };
                if self.button(Rect::new(kx, ky, kw, kh), &c.to_string(), PANEL2, true) && osk.text.len() < 16 {
                    osk.text.push(c);
                    osk.error.clear();
                }
                kx += kw + gap;
            }
            ky += kh + gap;
        }

        // zxcvbnm row with shift + backspace
        let sb = kw * 1.5;
        let rw = 7.0 * kw + 6.0 * gap + 2.0 * (sb + gap);
        let mut kx = x + (w - rw) / 2.0;
        let shift_col = if osk.shift { ACCENT } else { PANEL2 };
        if self.button(Rect::new(kx, ky, sb, kh), "Aa", shift_col, true) {
            osk.shift = !osk.shift;
        }
        kx += sb + gap;
        for ch in "zxcvbnm".chars() {
            let c = if osk.shift { ch.to_ascii_uppercase() } else { ch };
            if self.button(Rect::new(kx, ky, kw, kh), &c.to_string(), PANEL2, true) && osk.text.len() < 16 {
                osk.text.push(c);
                osk.error.clear();
            }
            kx += kw + gap;
        }
        if self.button(Rect::new(kx, ky, sb, kh), "<-", DANGER, true) {
            osk.text.pop();
        }
        ky += kh + gap;

        // bottom row
        let cancel_w = w * 0.3;
        let us_w = w * 0.2;
        let ok_w = w - cancel_w - us_w - 2.0 * gap;
        if self.button(Rect::new(x, ky, cancel_w, kh), "Cancel", PANEL2, true) {
            cancel = true;
        }
        if self.button(Rect::new(x + cancel_w + gap, ky, us_w, kh), "_", PANEL2, true) && osk.text.len() < 16 {
            osk.text.push('_');
            osk.error.clear();
        }
        if self.button(Rect::new(x + cancel_w + us_w + 2.0 * gap, ky, ok_w, kh), "ADD", ACCENT, true) {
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
        clear_background(BG);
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
        let skin_path = if prof.skin.is_empty() {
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
        window_width: 540,
        window_height: 900,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    install_panic_hook();
    clear_background(BG);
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
