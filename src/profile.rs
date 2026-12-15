use macroquad::prelude::*;
use std::fs;
use std::path::PathBuf;

const PROFILE_FILE: &str = "legacy_launcher_profile.txt";

#[derive(Clone)]
pub struct SkinOption {
    pub id: &'static str,
    pub name: &'static str,
    pub primary: Color,
    pub accent: Color,
}

pub fn available_skins() -> Vec<SkinOption> {
    vec![
        SkinOption {
            id: "classic_steve",
            name: "Classic Console Hero",
            primary: Color::from_rgba(45, 166, 178, 255),
            accent: Color::from_rgba(58, 72, 168, 255),
        },
        SkinOption {
            id: "crimson_knight",
            name: "Crimson Knight",
            primary: Color::from_rgba(196, 54, 54, 255),
            accent: Color::from_rgba(40, 40, 48, 255),
        },
        SkinOption {
            id: "emerald_ranger",
            name: "Emerald Ranger",
            primary: Color::from_rgba(56, 168, 88, 255),
            accent: Color::from_rgba(92, 64, 40, 255),
        },
        SkinOption {
            id: "golden_tuxedo",
            name: "Golden Legacy Tux",
            primary: Color::from_rgba(232, 184, 48, 255),
            accent: Color::from_rgba(28, 28, 34, 255),
        },
        SkinOption {
            id: "shadow_ninja",
            name: "Shadow Ninja",
            primary: Color::from_rgba(70, 74, 92, 255),
            accent: Color::from_rgba(145, 62, 186, 255),
        },
    ]
}

#[derive(Clone)]
pub struct MapPack {
    pub id: &'static str,
    pub title: &'static str,
    pub tag: &'static str,
    pub seed: u32,
}

pub fn available_maps() -> Vec<MapPack> {
    vec![
        MapPack {
            id: "fun_week_arena",
            title: "Fun Week Arena",
            tag: "FREE MINIGAME",
            seed: 101,
        },
        MapPack {
            id: "sky_glide_course",
            title: "Sky Glide Course",
            tag: "FREE MINIGAME",
            seed: 202,
        },
        MapPack {
            id: "classic_console_hills",
            title: "Legacy Console Hills",
            tag: "FREE WORLD",
            seed: 303,
        },
    ]
}

#[derive(Clone)]
pub struct LauncherData {
    pub offline_username: String,
    pub skin_index: usize,
    pub map_index: usize,
    pub game_downloaded: bool,
    pub low_spec_mode: bool,
}

impl Default for LauncherData {
    fn default() -> Self {
        Self {
            offline_username: "LegacyPlayer".to_string(),
            skin_index: 0,
            map_index: 0,
            game_downloaded: false,
            low_spec_mode: true,
        }
    }
}

fn storage_path() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        let mut p = PathBuf::from(home);
        p.push(PROFILE_FILE);
        return p;
    }
    PathBuf::from(PROFILE_FILE)
}

impl LauncherData {
    pub fn load() -> Self {
        let mut data = Self::default();
        let path = storage_path();
        if let Ok(content) = fs::read_to_string(&path) {
            for line in content.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    match k.trim() {
                        "username" => {
                            let clean = v.trim();
                            if !clean.is_empty() {
                                data.offline_username = clean.to_string();
                            }
                        }
                        "skin" => {
                            if let Ok(idx) = v.trim().parse::<usize>() {
                                data.skin_index = idx.min(available_skins().len().saturating_sub(1));
                            }
                        }
                        "map" => {
                            if let Ok(idx) = v.trim().parse::<usize>() {
                                data.map_index = idx.min(available_maps().len().saturating_sub(1));
                            }
                        }
                        "downloaded" => {
                            data.game_downloaded = v.trim() == "1";
                        }
                        "low_spec" => {
                            data.low_spec_mode = v.trim() == "1";
                        }
                        _ => {}
                    }
                }
            }
        }
        data
    }

    pub fn save(&self) {
        let content = format!(
            "username={}\nskin={}\nmap={}\ndownloaded={}\nlow_spec={}\n",
            self.offline_username.replace('\n', "").trim(),
            self.skin_index,
            self.map_index,
            if self.game_downloaded { "1" } else { "0" },
            if self.low_spec_mode { "1" } else { "0" },
        );
        let _ = fs::write(storage_path(), content);
    }
}
