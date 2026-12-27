use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMode {
    Hover,
    Click,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoverDelay {
    Fast,
    Normal,
    Relaxed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
    FollowWindows,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccentMode {
    Amber,
    WindowsAccent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillSize {
    Small,
    Normal,
    Large,
}

impl PillSize {
    pub fn scale(self) -> f32 {
        match self {
            PillSize::Small => 0.88,
            PillSize::Normal => 1.0,
            PillSize::Large => 1.15,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillOpacity {
    Full,
    Ninety,
    Eighty,
}

impl PillOpacity {
    pub fn alpha(self) -> f32 {
        match self {
            PillOpacity::Full => 1.0,
            PillOpacity::Ninety => 0.90,
            PillOpacity::Eighty => 0.80,
        }
    }
}

impl HoverDelay {
    pub fn open_ms(self) -> u32 {
        match self {
            HoverDelay::Fast => 80,
            HoverDelay::Normal => 220,
            HoverDelay::Relaxed => 450,
        }
    }

    pub fn close_ms(self) -> u32 {
        match self {
            HoverDelay::Fast => 180,
            HoverDelay::Normal => 400,
            HoverDelay::Relaxed => 750,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub open_mode: OpenMode,
    pub delay: HoverDelay,
    pub hide_in_fullscreen: bool,
    pub start_with_windows: bool,
    pub theme: ThemeMode,
    pub accent: AccentMode,
    pub size: PillSize,
    pub opacity: PillOpacity,
    pub popups_enabled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            open_mode: OpenMode::Hover,
            delay: HoverDelay::Normal,
            hide_in_fullscreen: true,
            start_with_windows: false,
            theme: ThemeMode::Dark,
            accent: AccentMode::Amber,
            size: PillSize::Normal,
            opacity: PillOpacity::Full,
            popups_enabled: true,
        }
    }
}

pub fn default_settings_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|base| PathBuf::from(base).join("HelperPill").join("settings.txt"))
}

pub fn parse_settings(text: &str) -> Settings {
    let mut settings = Settings::default();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, val)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        match key {
            "open_on" => match val {
                "hover" => settings.open_mode = OpenMode::Hover,
                "click" => settings.open_mode = OpenMode::Click,
                _ => {}
            },
            "delay" => match val {
                "fast" => settings.delay = HoverDelay::Fast,
                "normal" => settings.delay = HoverDelay::Normal,
                "relaxed" => settings.delay = HoverDelay::Relaxed,
                _ => {}
            },
            "hide_in_fullscreen" => match val {
                "true" => settings.hide_in_fullscreen = true,
                "false" => settings.hide_in_fullscreen = false,
                _ => {}
            },
            "start_with_windows" => match val {
                "true" => settings.start_with_windows = true,
                "false" => settings.start_with_windows = false,
                _ => {}
            },
            "theme" => match val {
                "dark" => settings.theme = ThemeMode::Dark,
                "light" => settings.theme = ThemeMode::Light,
                "follow_windows" => settings.theme = ThemeMode::FollowWindows,
                _ => {}
            },
            "accent" => match val {
                "amber" => settings.accent = AccentMode::Amber,
                "windows" => settings.accent = AccentMode::WindowsAccent,
                _ => {}
            },
            "size" => match val {
                "small" => settings.size = PillSize::Small,
                "normal" => settings.size = PillSize::Normal,
                "large" => settings.size = PillSize::Large,
                _ => {}
            },
            "opacity" => match val {
                "100" => settings.opacity = PillOpacity::Full,
                "90" => settings.opacity = PillOpacity::Ninety,
                "80" => settings.opacity = PillOpacity::Eighty,
                _ => {}
            },
            "popups_enabled" => match val {
                "true" => settings.popups_enabled = true,
                "false" => settings.popups_enabled = false,
                _ => {}
            },
            _ => {}
        }
    }
    settings
}

pub fn serialize_settings(settings: &Settings) -> String {
    let open_on = match settings.open_mode {
        OpenMode::Hover => "hover",
        OpenMode::Click => "click",
    };
    let delay = match settings.delay {
        HoverDelay::Fast => "fast",
        HoverDelay::Normal => "normal",
        HoverDelay::Relaxed => "relaxed",
    };
    let theme = match settings.theme {
        ThemeMode::Dark => "dark",
        ThemeMode::Light => "light",
        ThemeMode::FollowWindows => "follow_windows",
    };
    let accent = match settings.accent {
        AccentMode::Amber => "amber",
        AccentMode::WindowsAccent => "windows",
    };
    let size = match settings.size {
        PillSize::Small => "small",
        PillSize::Normal => "normal",
        PillSize::Large => "large",
    };
    let opacity = match settings.opacity {
        PillOpacity::Full => "100",
        PillOpacity::Ninety => "90",
        PillOpacity::Eighty => "80",
    };
    format!(
        "open_on={open_on}\ndelay={delay}\nhide_in_fullscreen={}\nstart_with_windows={}\ntheme={theme}\naccent={accent}\nsize={size}\nopacity={opacity}\npopups_enabled={}\n",
        settings.hide_in_fullscreen, settings.start_with_windows, settings.popups_enabled
    )
}

pub fn load_settings_from(path: &Path) -> Settings {
    match fs::read_to_string(path) {
        Ok(text) => parse_settings(&text),
        Err(_) => Settings::default(),
    }
}

pub fn save_settings_to(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serialize_settings(settings))
}

pub fn load_settings() -> Settings {
    match default_settings_path() {
        Some(path) => load_settings_from(&path),
        None => Settings::default(),
    }
}

pub fn save_settings(settings: &Settings) {
    if let Some(path) = default_settings_path() {
        let _ = save_settings_to(&path, settings);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_save_and_load_preserves_settings() {
        let dir = std::env::temp_dir().join(format!("helper_pill_cfg_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("HelperPill").join("settings.txt");

        let custom = Settings {
            open_mode: OpenMode::Click,
            delay: HoverDelay::Relaxed,
            hide_in_fullscreen: false,
            start_with_windows: true,
            theme: ThemeMode::FollowWindows,
            accent: AccentMode::WindowsAccent,
            size: PillSize::Large,
            opacity: PillOpacity::Eighty,
            popups_enabled: false,
        };
        save_settings_to(&path, &custom).unwrap();
        let loaded = load_settings_from(&path);
        assert_eq!(loaded, custom);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_or_damaged_settings_file_returns_defaults_safely() {
        let missing = std::env::temp_dir().join("nonexistent_helper_pill_settings_12345.txt");
        assert_eq!(load_settings_from(&missing), Settings::default());

        let damaged = "\0\0not_valid_line\nopen_on=bogus\ndelay=fast\nhide_in_fullscreen=maybe\nstart_with_windows=nope\ntheme=neon\naccent=windows\nsize=giant\nopacity=90\n";
        let parsed = parse_settings(damaged);
        assert_eq!(parsed.open_mode, OpenMode::Hover);
        assert_eq!(parsed.delay, HoverDelay::Fast);
        assert!(parsed.hide_in_fullscreen);
        assert!(!parsed.start_with_windows);
        assert_eq!(parsed.theme, ThemeMode::Dark);
        assert_eq!(parsed.accent, AccentMode::WindowsAccent);
        assert_eq!(parsed.size, PillSize::Normal);
        assert_eq!(parsed.opacity, PillOpacity::Ninety);
    }

    #[test]
    fn delay_presets_match_expected_milliseconds() {
        assert_eq!(HoverDelay::Fast.open_ms(), 80);
        assert_eq!(HoverDelay::Fast.close_ms(), 180);
        assert_eq!(HoverDelay::Normal.open_ms(), 220);
        assert_eq!(HoverDelay::Normal.close_ms(), 400);
        assert_eq!(HoverDelay::Relaxed.open_ms(), 450);
        assert_eq!(HoverDelay::Relaxed.close_ms(), 750);
    }
}
