//! Small persisted preferences in %LOCALAPPDATA%\PubOpener\settings.json.
//! Add app-specific fields here, always with `#[serde(default)]` so older
//! settings files keep loading.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Settings {
    /// Check for updates in the background and install them silently.
    #[serde(default = "default_true")]
    pub auto_update: bool,
    /// Unix seconds of the last background update check, to throttle to once
    /// a day.
    #[serde(default)]
    pub last_update_check: u64,
    /// Files opened lately, newest first.
    #[serde(default)]
    pub recent: Vec<String>,
    /// Page pictures: "png" or "jpg".
    #[serde(default = "default_picture_format")]
    pub picture_format: String,
    /// Page pictures: dots per inch.
    #[serde(default = "default_dpi")]
    pub picture_dpi: u32,
    /// Batch: write PDFs into `batch_folder` instead of beside each file.
    #[serde(default)]
    pub batch_to_folder: bool,
    #[serde(default)]
    pub batch_folder: String,
    /// Viewer: fit the page width rather than the whole page.
    #[serde(default)]
    pub fit_width: bool,
    /// Licence key, if one was entered (only used once a paid tier exists).
    #[serde(default)]
    pub license_key: String,
    /// Display language; `None` follows Windows.
    #[serde(default)]
    pub language: Option<crate::i18n::Lang>,
}

fn default_picture_format() -> String {
    "png".into()
}

fn default_dpi() -> u32 {
    150
}

/// Most recent files kept.
pub const RECENT_MAX: usize = 6;

impl Settings {
    /// Puts `path` first in the recent list.
    pub fn remember(&mut self, path: &str) {
        self.recent.retain(|p| !p.eq_ignore_ascii_case(path));
        self.recent.insert(0, path.to_owned());
        self.recent.truncate(RECENT_MAX);
    }
}

fn default_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_update: true,
            last_update_check: 0,
            recent: Vec::new(),
            picture_format: default_picture_format(),
            picture_dpi: default_dpi(),
            batch_to_folder: false,
            batch_folder: String::new(),
            fit_width: false,
            license_key: String::new(),
            language: None,
        }
    }
}

pub fn data_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into()))
        .join("PubOpener")
}

fn settings_path() -> std::path::PathBuf {
    data_dir().join("settings.json")
}

pub fn load() -> Settings {
    std::fs::read_to_string(settings_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(settings: &Settings) {
    let _ = std::fs::create_dir_all(data_dir());
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = std::fs::write(settings_path(), json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_settings_files_still_load() {
        let s: Settings = serde_json::from_str(r#"{"auto_update": false}"#).unwrap();
        assert!(!s.auto_update);
        assert_eq!(s.picture_dpi, 150);
        assert_eq!(s.picture_format, "png");
    }

    #[test]
    fn recent_files_are_newest_first_without_repeats() {
        let mut s = Settings::default();
        for i in 0..8 {
            s.remember(&format!(r"C:\{i}.pub"));
        }
        s.remember(r"c:\5.PUB");
        assert_eq!(s.recent.len(), RECENT_MAX);
        assert_eq!(s.recent[0], r"c:\5.PUB");
        assert_eq!(s.recent.iter().filter(|p| p.eq_ignore_ascii_case(r"C:\5.pub")).count(), 1);
    }
}
