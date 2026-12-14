use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MonitorMode {
    #[default]
    PerMonitor,
    Clone,
    Span,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub active_theme: String,
    pub monitor_mode: MonitorMode,
    pub auto_pause_fullscreen: bool,
    #[serde(default = "default_true")]
    pub auto_start: bool,
    pub target_fps: u32,
    #[serde(default)]
    pub monitor_themes: HashMap<String, String>,
}

fn default_true() -> bool {
    true
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            active_theme: "cyberpunk".to_string(),
            monitor_mode: MonitorMode::PerMonitor,
            auto_pause_fullscreen: true,
            auto_start: true,
            target_fps: 30,
            monitor_themes: HashMap::new(),
        }
    }
}

impl AppConfig {
    pub fn load_or_default(path: &Path) -> Self {
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Ok(cfg) = toml::from_str::<Self>(&raw) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let content = toml::to_string_pretty(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeConfig {
    pub name: String,
    pub background_color: [u8; 4],
    pub accent_color: [u8; 4],
    pub text_color: [u8; 4],
    pub muted_color: [u8; 4],
    pub border_width: f32,
    #[serde(default)]
    pub widgets: Vec<WidgetConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetRect {
    /// Normalized coordinates [0.0, 1.0] relative to canvas width/height
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetConfig {
    pub id: String,
    pub title: String,
    pub rect: WidgetRect,
    pub z_index: i32,
    pub visible: bool,
    pub show_frame: bool,
    pub kind: WidgetKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum WidgetKind {
    Visual {
        media_path: String,
        pixel_art: bool,
        cyberpunk_tint: bool,
    },
    Audio {
        bar_count: usize,
        cyberpunk_thumbnail: bool,
        show_status: bool,
    },
    Calendar {
        show_mini_month: bool,
    },
    Log {
        max_rows: usize,
        refresh_ms: u64,
    },
    Numbers {
        columns: usize,
        rows: usize,
        refresh_ms: u64,
    },
    WorldClock {
        zones: Vec<TimezoneEntry>,
    },
    Countdown {
        targets: Vec<CountdownTarget>,
    },
    Shader {
        shader_path: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimezoneEntry {
    pub label: String,
    pub tz: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CountdownTarget {
    pub label: String,
    /// ISO-8601 date/time string, e.g. "2027-01-01T00:00:00+07:00"
    pub target_iso: String,
}

impl ThemeConfig {
    pub fn default_cyberpunk() -> Self {
        Self {
            name: "cyberpunk".to_string(),
            background_color: [6, 4, 12, 255],
            accent_color: [224, 0, 214, 255],
            text_color: [240, 235, 255, 255],
            muted_color: [165, 110, 185, 255],
            border_width: 2.0,
            widgets: vec![
                WidgetConfig {
                    id: "life".to_string(),
                    title: "NIGHT TRAIN".to_string(),
                    rect: WidgetRect {
                        x: 0.0,
                        y: 0.0,
                        w: 0.32,
                        h: 0.72,
                    },
                    z_index: 1,
                    visible: true,
                    show_frame: true,
                    kind: WidgetKind::Visual {
                        media_path: "assets/themes/cyberpunk/media/city_left.gif".to_string(),
                        pixel_art: true,
                        cyberpunk_tint: false,
                    },
                },
                WidgetConfig {
                    id: "audio".to_string(),
                    title: "AUDIO".to_string(),
                    rect: WidgetRect {
                        x: 0.32,
                        y: 0.0,
                        w: 0.38,
                        h: 0.27,
                    },
                    z_index: 2,
                    visible: true,
                    show_frame: true,
                    kind: WidgetKind::Audio {
                        bar_count: 48,
                        cyberpunk_thumbnail: true,
                        show_status: true,
                    },
                },
                WidgetConfig {
                    id: "calendar".to_string(),
                    title: "CALENDAR".to_string(),
                    rect: WidgetRect {
                        x: 0.70,
                        y: 0.0,
                        w: 0.30,
                        h: 0.27,
                    },
                    z_index: 2,
                    visible: true,
                    show_frame: true,
                    kind: WidgetKind::Calendar {
                        show_mini_month: true,
                    },
                },
                WidgetConfig {
                    id: "log".to_string(),
                    title: "LOG".to_string(),
                    rect: WidgetRect {
                        x: 0.32,
                        y: 0.27,
                        w: 0.38,
                        h: 0.45,
                    },
                    z_index: 2,
                    visible: true,
                    show_frame: true,
                    kind: WidgetKind::Log {
                        max_rows: 18,
                        refresh_ms: 1500,
                    },
                },
                WidgetConfig {
                    id: "eyes".to_string(),
                    title: "EYES".to_string(),
                    rect: WidgetRect {
                        x: 0.305,
                        y: 0.35,
                        w: 0.205,
                        h: 0.37,
                    },
                    z_index: 5,
                    visible: true,
                    show_frame: true,
                    kind: WidgetKind::Visual {
                        media_path: "assets/themes/cyberpunk/media/eyes.gif".to_string(),
                        pixel_art: true,
                        cyberpunk_tint: false,
                    },
                },
                WidgetConfig {
                    id: "numbers".to_string(),
                    title: "NUMBERS".to_string(),
                    rect: WidgetRect {
                        x: 0.665,
                        y: 0.27,
                        w: 0.20,
                        h: 0.27,
                    },
                    z_index: 6,
                    visible: true,
                    show_frame: true,
                    kind: WidgetKind::Numbers {
                        columns: 3,
                        rows: 9,
                        refresh_ms: 180,
                    },
                },
                WidgetConfig {
                    id: "city_right".to_string(),
                    title: "LAKE".to_string(),
                    rect: WidgetRect {
                        x: 0.70,
                        y: 0.27,
                        w: 0.30,
                        h: 0.73,
                    },
                    z_index: 1,
                    visible: true,
                    show_frame: false,
                    kind: WidgetKind::Visual {
                        media_path: "assets/themes/cyberpunk/media/city_right.gif".to_string(),
                        pixel_art: true,
                        cyberpunk_tint: false,
                    },
                },
                WidgetConfig {
                    id: "countdown".to_string(),
                    title: "COUNTDOWN".to_string(),
                    rect: WidgetRect {
                        x: 0.0,
                        y: 0.72,
                        w: 0.32,
                        h: 0.28,
                    },
                    z_index: 2,
                    visible: true,
                    show_frame: true,
                    kind: WidgetKind::Countdown {
                        targets: vec![
                            CountdownTarget {
                                label: "New Year 2027".to_string(),
                                target_iso: "2027-01-01T00:00:00+07:00".to_string(),
                            },
                            CountdownTarget {
                                label: "System Cycle".to_string(),
                                target_iso: "2026-12-31T23:59:59+07:00".to_string(),
                            },
                        ],
                    },
                },
                WidgetConfig {
                    id: "world_clock".to_string(),
                    title: "WORLD CLOCK".to_string(),
                    rect: WidgetRect {
                        x: 0.32,
                        y: 0.72,
                        w: 0.38,
                        h: 0.28,
                    },
                    z_index: 2,
                    visible: true,
                    show_frame: true,
                    kind: WidgetKind::WorldClock {
                        zones: vec![
                            TimezoneEntry {
                                label: "TYO".to_string(),
                                tz: "Asia/Tokyo".to_string(),
                            },
                            TimezoneEntry {
                                label: "NYC".to_string(),
                                tz: "America/New_York".to_string(),
                            },
                        ],
                    },
                },
            ],
        }
    }

    pub fn load_or_create(path: &Path) -> Self {
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Ok(cfg) = toml::from_str::<Self>(&raw) {
                return cfg;
            }
        }
        let default = Self::default_cyberpunk();
        let _ = default.save(path);
        default
    }

    pub fn save(&self, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let content = toml::to_string_pretty(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }
}

pub fn theme_path(theme_name: &str) -> PathBuf {
    PathBuf::from("assets")
        .join("themes")
        .join(theme_name)
        .join("theme.toml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cyberpunk_theme_toml_roundtrip() {
        let theme = ThemeConfig::default_cyberpunk();
        let serialized = toml::to_string_pretty(&theme).expect("serialize theme");
        let parsed: ThemeConfig = toml::from_str(&serialized).expect("deserialize theme");
        assert_eq!(parsed.name, "cyberpunk");
        assert_eq!(parsed.widgets.len(), theme.widgets.len());
    }

    #[test]
    fn app_config_toml_roundtrip() {
        let cfg = AppConfig::default();
        let serialized = toml::to_string_pretty(&cfg).expect("serialize app config");
        let parsed: AppConfig = toml::from_str(&serialized).expect("deserialize app config");
        assert_eq!(parsed.active_theme, "cyberpunk");
        assert_eq!(parsed.monitor_mode, MonitorMode::PerMonitor);
    }
}
