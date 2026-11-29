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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AppLanguage {
    #[default]
    En,
    Pt,
}

impl From<AppLanguage> for paint_core::i18n::Language {
    fn from(value: AppLanguage) -> Self {
        match value {
            AppLanguage::En => Self::En,
            AppLanguage::Pt => Self::Pt,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum UiScale {
    #[default]
    Default,
    Medium,
    Large,
}

impl UiScale {
    pub fn factor(self) -> f32 {
        match self {
            Self::Default => 1.0,
            Self::Medium => 1.15,
            Self::Large => 1.30,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiProviderConfig {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub endpoint: String,
    pub model: String,
    pub api_key: String,
    pub enabled: bool,
}

impl Default for AiProviderConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            kind: "openai-compatible".to_string(),
            endpoint: String::new(),
            model: String::new(),
            api_key: String::new(),
            enabled: false,
        }
    }
}

pub fn default_ai_providers() -> Vec<AiProviderConfig> {
    vec![
        AiProviderConfig {
            id: "ollama".into(),
            name: "Ollama (Local)".into(),
            kind: "ollama".into(),
            endpoint: "http://127.0.0.1:11434".into(),
            model: "llava".into(),
            api_key: String::new(),
            enabled: false,
        },
        AiProviderConfig {
            id: "anthropic".into(),
            name: "Claude (Anthropic)".into(),
            kind: "anthropic".into(),
            endpoint: "https://api.anthropic.com/v1".into(),
            model: "claude-sonnet-4-6".into(),
            api_key: String::new(),
            enabled: false,
        },
        AiProviderConfig {
            id: "openai".into(),
            name: "ChatGPT (OpenAI)".into(),
            kind: "openai".into(),
            endpoint: "https://api.openai.com/v1".into(),
            model: "gpt-image-1".into(),
            api_key: String::new(),
            enabled: false,
        },
        AiProviderConfig {
            id: "grok".into(),
            name: "Grok (xAI)".into(),
            kind: "openai-compatible".into(),
            endpoint: "https://api.x.ai/v1".into(),
            model: "grok-2-image".into(),
            api_key: String::new(),
            enabled: false,
        },
        AiProviderConfig {
            id: "mcp".into(),
            name: "MCP Server".into(),
            kind: "mcp".into(),
            endpoint: "stdio://npx -y @modelcontextprotocol/server-filesystem".into(),
            model: String::new(),
            api_key: String::new(),
            enabled: false,
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
    pub theme: ThemeMode,
    pub ui_scale: UiScale,
    pub language: AppLanguage,
    pub open_directory: Option<PathBuf>,
    pub recent_files: Vec<PathBuf>,
    pub show_rulers: bool,
    pub show_grid: bool,
    pub show_statusbar: bool,
    pub show_thumbnail: bool,
    pub auto_hide_toolbar: bool,
    pub antialias: bool,
    pub center_canvas: bool,
    pub ai_providers: Vec<AiProviderConfig>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 780,
            maximized: false,
            theme: ThemeMode::System,
            ui_scale: UiScale::Default,
            language: AppLanguage::En,
            open_directory: None,
            recent_files: Vec::new(),
            show_rulers: false,
            show_grid: false,
            show_statusbar: true,
            show_thumbnail: false,
            auto_hide_toolbar: false,
            antialias: true,
            center_canvas: true,
            ai_providers: default_ai_providers(),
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
