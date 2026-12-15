mod player;
mod profile;
mod world;

use macroquad::prelude::*;
use player::Player;
use profile::{available_maps, available_skins, LauncherData};
use world::World;

#[derive(PartialEq, Eq)]
enum AppScreen {
    Launcher,
    Downloading,
    AccountModal,
    InGame,
}

fn point_in_rect(px: f32, py: f32, rx: f32, ry: f32, rw: f32, rh: f32) -> bool {
    px >= rx && px <= rx + rw && py >= ry && py <= ry + rh
}

fn draw_button(x: f32, y: f32, w: f32, h: f32, label: &str, active: bool) -> bool {
    let (mx, my) = mouse_position();
    let hovered = point_in_rect(mx, my, x, y, w, h);
    let clicked = is_mouse_button_pressed(MouseButton::Left) && hovered;

    let bg = if active {
        Color::from_rgba(68, 152, 76, 255)
    } else if hovered {
        Color::from_rgba(88, 96, 118, 255)
    } else {
        Color::from_rgba(52, 58, 74, 255)
    };

    draw_rectangle(x, y, w, h, bg);
    draw_rectangle_lines(x, y, w, h, 2.0, WHITE);
    draw_text(label, x + 14.0, y + h * 0.65, 20.0, WHITE);
    clicked
}

fn window_conf() -> Conf {
    Conf {
        window_title: "Legacy Console Launcher RS".to_owned(),
        window_width: 1280,
        window_height: 720,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut data = LauncherData::load();
    let skins = available_skins();
    let maps = available_maps();

    let mut screen = AppScreen::Launcher;
    let mut download_progress: f32 = if data.game_downloaded { 1.0 } else { 0.0 };
    let mut name_buffer = data.offline_username.clone();
    let mut world: Option<World> = None;
    let mut player = Player::new();

    loop {
        let dt = get_frame_time();
        let sw = screen_width();
        let sh = screen_height();

        match screen {
            AppScreen::Launcher => {
                clear_background(Color::from_rgba(24, 28, 38, 255));

                draw_rectangle(0.0, 0.0, sw, 64.0, Color::from_rgba(36, 42, 58, 255));
                draw_line(0.0, 64.0, sw, 64.0, 2.0, GOLD);
                draw_text("LEGACY CONSOLE LAUNCHER", 24.0, 40.0, 24.0, WHITE);

                let account_btn_w = 180.0;
                let account_btn_x = sw - account_btn_w - 20.0;
                if draw_button(account_btn_x, 12.0, account_btn_w, 40.0, "+ Add Account", false) {
                    name_buffer = data.offline_username.clone();
                    screen = AppScreen::AccountModal;
                }

                let badge_text = format!("Offline: {}", data.offline_username);
                draw_text(&badge_text, account_btn_x - 240.0, 39.0, 18.0, GOLD);

                let panel_x = 28.0;
                let panel_y = 86.0;
                let panel_w = (sw * 0.46).max(300.0);
                let panel_h = sh - 185.0;

                draw_rectangle(panel_x, panel_y, panel_w, panel_h, Color::from_rgba(33, 38, 52, 255));
                draw_rectangle_lines(panel_x, panel_y, panel_w, panel_h, 2.0, LIGHTGRAY);
                draw_text("FREE MAPS & FUN WEEK", panel_x + 16.0, panel_y + 30.0, 20.0, GOLD);

                for (i, m) in maps.iter().enumerate() {
                    let by = panel_y + 48.0 + i as f32 * 56.0;
                    let label = format!("{} [{}]", m.title, m.tag);
                    if draw_button(panel_x + 16.0, by, panel_w - 32.0, 44.0, &label, data.map_index == i) {
                        data.map_index = i;
                        data.save();
                    }
                }

                let low_spec_label = if data.low_spec_mode {
                    "Low-Spec Performance Boost: ON"
                } else {
                    "Low-Spec Performance Boost: OFF"
                };
                if draw_button(
                    panel_x + 16.0,
                    panel_y + panel_h - 60.0,
                    panel_w - 32.0,
                    44.0,
                    low_spec_label,
                    data.low_spec_mode,
                ) {
                    data.low_spec_mode = !data.low_spec_mode;
                    data.save();
                }

                let r_x = panel_x + panel_w + 24.0;
                let r_w = (sw - r_x - 28.0).max(260.0);

                draw_rectangle(r_x, panel_y, r_w, panel_h, Color::from_rgba(33, 38, 52, 255));
                draw_rectangle_lines(r_x, panel_y, r_w, panel_h, 2.0, LIGHTGRAY);
                draw_text("UNLOCKED SKINS (ALL FREE)", r_x + 16.0, panel_y + 30.0, 20.0, GOLD);

                let active_skin = &skins[data.skin_index];
                draw_rectangle(r_x + 16.0, panel_y + 48.0, 48.0, 48.0, active_skin.primary);
                draw_rectangle(r_x + 28.0, panel_y + 60.0, 24.0, 24.0, active_skin.accent);
                draw_text(active_skin.name, r_x + 76.0, panel_y + 78.0, 20.0, WHITE);

                for (i, s) in skins.iter().enumerate() {
                    let sy = panel_y + 112.0 + i as f32 * 48.0;
                    if sy + 40.0 < panel_y + panel_h - 10.0 {
                        let s_label = format!("Skin: {}", s.name);
                        if draw_button(r_x + 16.0, sy, r_w - 32.0, 40.0, &s_label, data.skin_index == i) {
                            data.skin_index = i;
                            data.save();
                        }
                    }
                }

                let act_y = sh - 80.0;
                if !data.game_downloaded {
                    if draw_button(28.0, act_y, 260.0, 52.0, "DOWNLOAD GAME FILES", false) {
                        download_progress = 0.0;
                        screen = AppScreen::Downloading;
                    }
                    draw_text(
                        "Step 1: Download Rust game assets to local storage",
                        304.0,
                        act_y + 32.0,
                        18.0,
                        LIGHTGRAY,
                    );
                } else {
                    if draw_button(28.0, act_y, 220.0, 52.0, "PLAY", true) {
                        let selected_map = &maps[data.map_index];
                        world = Some(World::new(selected_map.seed, data.low_spec_mode));
                        player = Player::new();
                        screen = AppScreen::InGame;
                    }
                    if draw_button(264.0, act_y, 220.0, 52.0, "RE-DOWNLOAD", false) {
                        download_progress = 0.0;
                        screen = AppScreen::Downloading;
                    }
                    draw_text(
                        "Files saved locally. Multiplayer coming later with dedicated servers.",
                        500.0,
                        act_y + 32.0,
                        17.0,
                        LIGHTGRAY,
                    );
                }
            }

            AppScreen::Downloading => {
                clear_background(Color::from_rgba(20, 24, 34, 255));
                download_progress = (download_progress + dt * 0.45).min(1.0);

                draw_text("DOWNLOADING LEGACY CRAFT RUST FILES...", 40.0, 140.0, 26.0, WHITE);
                draw_text(
                    "Saving world templates, textures, and offline profile...",
                    40.0,
                    180.0,
                    18.0,
                    GOLD,
                );

                let bar_x = 40.0;
                let bar_y = 220.0;
                let bar_w = (sw - 80.0).max(200.0);
                draw_rectangle(bar_x, bar_y, bar_w, 34.0, DARKGRAY);
                draw_rectangle(bar_x, bar_y, bar_w * download_progress, 34.0, GREEN);
                draw_rectangle_lines(bar_x, bar_y, bar_w, 34.0, 2.0, WHITE);

                let pct = (download_progress * 100.0) as u32;
                draw_text(&format!("{}%", pct), bar_x + 12.0, bar_y + 24.0, 20.0, WHITE);

                if download_progress >= 1.0 {
                    data.game_downloaded = true;
                    data.save();
                    screen = AppScreen::Launcher;
                }
            }

            AppScreen::AccountModal => {
                clear_background(Color::from_rgba(18, 22, 32, 255));
                draw_text("OFFLINE ACCOUNT SETUP", 40.0, 90.0, 28.0, GOLD);
                draw_text(
                    "Legacy Console uses local offline accounts only. Saved on your device.",
                    40.0,
                    126.0,
                    18.0,
                    LIGHTGRAY,
                );

                while let Some(c) = get_char_pressed() {
                    if !c.is_control() && name_buffer.len() < 20 {
                        name_buffer.push(c);
                    }
                }
                if is_key_pressed(KeyCode::Backspace) {
                    name_buffer.pop();
                }

                draw_rectangle(40.0, 160.0, 420.0, 48.0, Color::from_rgba(40, 46, 62, 255));
                draw_rectangle_lines(40.0, 160.0, 420.0, 48.0, 2.0, WHITE);
                draw_text(&name_buffer, 54.0, 192.0, 22.0, WHITE);

                if draw_button(40.0, 232.0, 180.0, 46.0, "Save Account", true) {
                    let trimmed = name_buffer.trim();
                    if !trimmed.is_empty() {
                        data.offline_username = trimmed.to_string();
                        data.save();
                    }
                    screen = AppScreen::Launcher;
                }

                if draw_button(240.0, 232.0, 160.0, 46.0, "Cancel", false) {
                    screen = AppScreen::Launcher;
                }

                draw_text(
                    "Type on keyboard or tap quick names below:",
                    40.0,
                    310.0,
                    18.0,
                    LIGHTGRAY,
                );
                if draw_button(40.0, 336.0, 180.0, 42.0, "Use: SkyLegacy", false) {
                    name_buffer = "SkyLegacy".to_string();
                }
                if draw_button(240.0, 336.0, 180.0, 42.0, "Use: ConsoleHero", false) {
                    name_buffer = "ConsoleHero".to_string();
                }
            }

            AppScreen::InGame => {
                let mut move_vec = Vec2::ZERO;
                let mut look_vec = Vec2::ZERO;
                for touch in touches() {
                    if touch.position.x < sw * 0.45 && touch.position.y > sh * 0.5 {
                        move_vec.y = 1.0;
                    } else if touch.position.x >= sw * 0.55 {
                        look_vec.x = if touch.position.x > sw * 0.78 { 1.0 } else { -1.0 };
                    }
                }

                player.update(dt, move_vec, look_vec);

                clear_background(Color::from_rgba(122, 176, 252, 255));

                set_camera(&Camera3D {
                    position: player.pos,
                    up: vec3(0.0, 1.0, 0.0),
                    target: player.pos + player.forward(),
                    ..Default::default()
                });

                if let Some(ref w) = world {
                    w.draw(data.low_spec_mode);
                }

                set_default_camera();

                let active_skin = &skins[data.skin_index];
                let active_map = &maps[data.map_index];
                draw_rectangle(14.0, 14.0, 360.0, 66.0, Color::from_rgba(20, 24, 34, 190));
                draw_text(
                    &format!("Player: {} | Skin: {}", data.offline_username, active_skin.name),
                    24.0,
                    38.0,
                    17.0,
                    WHITE,
                );
                draw_text(
                    &format!("Map: {} | Low-Spec: {}", active_map.title, if data.low_spec_mode { "ON" } else { "OFF" }),
                    24.0,
                    62.0,
                    16.0,
                    GOLD,
                );

                if draw_button(sw - 160.0, 14.0, 140.0, 42.0, "Launcher", false) {
                    screen = AppScreen::Launcher;
                }
            }
        }

        next_frame().await;
    }
}
