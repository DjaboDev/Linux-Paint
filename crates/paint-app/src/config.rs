use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
    pub theme: ThemeMode,
    pub open_directory: Option<PathBuf>,
    pub recent_files: Vec<PathBuf>,
    pub show_rulers: bool,
    pub show_grid: bool,
    pub show_statusbar: bool,
    pub antialias: bool,
    #[serde(default = "default_true")]
    pub center_canvas: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 760,
            maximized: false,
            theme: ThemeMode::System,
            open_directory: None,
            recent_files: Vec::new(),
            show_rulers: true,
            show_grid: false,
            show_statusbar: true,
            antialias: true,
            center_canvas: true,
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("linux-paint")
            .join("config.toml")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(text) = fs::read_to_string(&path)
            && let Ok(mut cfg) = toml::from_str::<AppConfig>(&text)
        {
            cfg.recent_files.retain(|p| p.is_file());
            return cfg;
        }
        // Seamless one-time migration of open_directory/recent_files from legacy v0.4.x config
        let mut cfg = Self::default();
        if let Some(legacy) = dirs::config_dir()
            .map(|d| d.join("ClassicPaint").join("ClassicPaint.conf"))
            .filter(|p| p.is_file())
            && let Ok(text) = fs::read_to_string(legacy)
        {
            for line in text.lines() {
                if let Some(val) = line.strip_prefix("open_directory=") {
                    let p = PathBuf::from(val.trim());
                    if p.is_dir() {
                        cfg.open_directory = Some(p);
                    }
                } else if let Some(val) = line.strip_prefix("maximized=") {
                    cfg.maximized = val.trim().eq_ignore_ascii_case("true");
                }
            }
        }
        cfg
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(text) = toml::to_string_pretty(self) {
            let _ = fs::write(path, text);
        }
    }

    pub fn effective_open_dir(&self) -> PathBuf {
        self.open_directory
            .as_ref()
            .filter(|p| p.is_dir())
            .cloned()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("/"))
    }

    pub fn remember_file(&mut self, path: &Path) {
        if let Some(parent) = path.parent()
            && parent.is_dir()
        {
            self.open_directory = Some(parent.to_path_buf());
        }
        self.recent_files.retain(|p| p != path && p.is_file());
        self.recent_files.insert(0, path.to_path_buf());
        self.recent_files.truncate(10);
        self.save();
    }

    pub fn clear_recent(&mut self) {
        self.recent_files.clear();
        self.save();
    }
}
