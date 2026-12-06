// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{App, BorrowAppContext as _, KeyBinding, px};
use settings::{KeymapFile, KeymapFileLoadResult, MigrationStatus, Settings, SettingsStore};
use terminal::terminal_settings::TerminalSettings;
use theme::ActiveTheme;
use theme_settings::ThemeSettings;
use util::paths::home_dir;

const CONFIG_DIR_ENV: &str = "TARS_CONFIG_DIR";
const STATE_DIR_ENV: &str = "TARS_STATE_DIR";
const CONFIG_DIR_NAME: &str = "tars-terminal";
const STATE_DIR_NAME: &str = "tars-terminal";
const SETTINGS_FILE_NAME: &str = "settings.json";
const KEYMAP_FILE_NAME: &str = "keymap.json";

static RUNNING_INDICATOR: AtomicBool = AtomicBool::new(true);

const DEFAULT_SETTINGS: &str = "{
  \"terminal\": {
    \"font_size\": 13,
    \"cursor_shape\": \"bar\",
    \"bell\": \"system\",
    \"running_indicator\": true
  }
}
";

const DEFAULT_KEYMAP: &str = "[
  {
    \"context\": \"Terminal\",
    \"bindings\": {}
  }
]
";

pub fn state_dir() -> PathBuf {
    match std::env::var_os(STATE_DIR_ENV) {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => home_dir().join(".local").join("state").join(STATE_DIR_NAME),
    }
}

pub fn config_dir() -> PathBuf {
    match std::env::var_os(CONFIG_DIR_ENV) {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => home_dir().join(".config").join(CONFIG_DIR_NAME),
    }
}

pub fn settings_path() -> PathBuf {
    config_dir().join(SETTINGS_FILE_NAME)
}

pub fn keymap_path() -> PathBuf {
    config_dir().join(KEYMAP_FILE_NAME)
}

pub fn load_settings(cx: &mut App) {
    let path = settings_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(error) => {
            eprintln!("failed to read {}: {error}", path.display());
            return;
        }
    };
    apply_settings(cx, &text);
}

/// Rewrites one value in settings.json and applies the file again. A file that
/// does not parse is left alone, the rest of the settings keep running.
pub fn change_setting(cx: &mut App, change: impl FnOnce(&mut serde_json::Value)) {
    let path = settings_path();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| DEFAULT_SETTINGS.to_string());
    let mut value: serde_json::Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            eprintln!(
                "not changing {}, it does not parse: {error}",
                path.display()
            );
            return;
        }
    };
    change(&mut value);
    let text = serde_json::to_string_pretty(&value).expect("settings value serializes");
    if let Err(error) = std::fs::write(&path, &text) {
        eprintln!("failed to write {}: {error}", path.display());
        return;
    }
    apply_settings(cx, &text);
    cx.refresh_windows();
}

/// Zed ships with the bell off. A file that does not say gets the system
/// sound, so the setting is only written when the user turns it off.
fn with_default_bell(text: &str) -> String {
    let plain = text
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&plain) else {
        return text.to_string();
    };
    if !value.is_object() {
        return text.to_string();
    }
    let terminal = value
        .as_object_mut()
        .expect("checked above")
        .entry("terminal")
        .or_insert_with(|| serde_json::json!({}));
    if let Some(terminal) = terminal.as_object_mut() {
        terminal
            .entry("bell")
            .or_insert_with(|| serde_json::json!("system"));
    }
    value.to_string()
}

fn apply_settings(cx: &mut App, text: &str) {
    RUNNING_INDICATOR.store(parse_running_indicator(text), Ordering::Relaxed);
    let path = settings_path();
    let text = with_default_bell(text);
    let result =
        cx.update_global::<SettingsStore, _>(|store, cx| store.set_user_settings(&text, cx));
    if let Some(error) = result.parse_error() {
        eprintln!(
            "settings error in {} (other values may still apply): {error}",
            path.display()
        );
    }
    if let MigrationStatus::Failed { error } = &result.migration_status {
        eprintln!("settings migration failed, {}: {error}", path.display());
    }
}

/// Terminal font size in pixels as it renders now.
pub fn font_size(cx: &App) -> f32 {
    f32::from(
        TerminalSettings::get_global(cx)
            .font_size
            .unwrap_or_else(|| px(DEFAULT_FONT_SIZE)),
    )
}

pub const DEFAULT_FONT_SIZE: f32 = 13.;
pub const MIN_FONT_SIZE: f32 = 8.;
pub const MAX_FONT_SIZE: f32 = 40.;
pub const LIGHT_THEME: &str = "One Light";
pub const DARK_THEME: &str = "One Dark";

pub fn set_font_size(size: f32, cx: &mut App) {
    let size = (size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE) * 10.).round() / 10.;
    change_setting(cx, |value| value["terminal"]["font_size"] = size.into());
}

pub fn theme_is_dark(cx: &App) -> bool {
    // Read from the setting, not the live theme: the theme itself reloads a tick later.
    let name = ThemeSettings::get_global(cx)
        .theme
        .name(theme::SystemAppearance::global(cx).0);
    let registry = theme::ThemeRegistry::global(cx);
    match registry.get(&name.0) {
        Ok(active) => active.appearance == theme::Appearance::Dark,
        Err(_) => cx.theme().appearance == theme::Appearance::Dark,
    }
}

pub fn set_theme(name: &'static str, cx: &mut App) {
    change_setting(cx, |value| value["theme"] = name.into());
}

pub fn running_indicator() -> bool {
    RUNNING_INDICATOR.load(Ordering::Relaxed)
}

pub fn set_running_indicator(on: bool, cx: &mut App) {
    change_setting(cx, |value| {
        value["terminal"]["running_indicator"] = on.into()
    });
}

fn parse_running_indicator(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|value| value["terminal"]["running_indicator"].as_bool())
        .unwrap_or(true)
}

pub fn load_keymap(cx: &mut App) -> Vec<KeyBinding> {
    let path = keymap_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            eprintln!("failed to read {}: {error}", path.display());
            return Vec::new();
        }
    };

    match KeymapFile::load(&text, cx) {
        KeymapFileLoadResult::Success { key_bindings } => key_bindings,
        KeymapFileLoadResult::SomeFailedToLoad {
            key_bindings,
            error_message,
        } => {
            eprintln!("keymap partly loaded, {}: {error_message}", path.display());
            key_bindings
        }
        KeymapFileLoadResult::JsonParseFailure { error } => {
            eprintln!("keymap not loaded, {}: {error:#}", path.display());
            Vec::new()
        }
    }
}

pub fn write_defaults_if_missing() {
    let dir = config_dir();
    if let Err(error) = std::fs::create_dir_all(&dir) {
        eprintln!("failed to create {}: {error}", dir.display());
        return;
    }
    write_if_missing(&dir.join(SETTINGS_FILE_NAME), DEFAULT_SETTINGS);
    write_if_missing(&dir.join(KEYMAP_FILE_NAME), DEFAULT_KEYMAP);
}

fn write_if_missing(path: &std::path::Path, content: &str) {
    if path.exists() {
        return;
    }
    if let Err(error) = std::fs::write(path, content) {
        eprintln!("failed to write {}: {error}", path.display());
    }
}

pub fn debug_state(cx: &App, user_bindings: usize) {
    let terminal_settings = TerminalSettings::get_global(cx);
    let theme_settings = ThemeSettings::get_global(cx);

    let font_family = terminal_settings.font_family.as_ref().map_or_else(
        || theme_settings.buffer_font.family.to_string(),
        |family| family.0.to_string(),
    );
    let font_size = f32::from(terminal_settings.font_size.map_or_else(
        || theme_settings.buffer_font_size(cx),
        |size| theme_settings::adjusted_font_size(size, cx),
    ));

    eprintln!(
        "[debug] config {} font {font_family} size {font_size} line height {} theme {} user key bindings {user_bindings}",
        config_dir().display(),
        terminal_settings.line_height.value(),
        cx.theme().name,
    );
}

#[cfg(test)]
mod tests {
    use super::parse_running_indicator;

    #[test]
    fn bell_defaults_to_system_when_missing() {
        use super::with_default_bell;
        let filled = with_default_bell("{\"terminal\": {\"font_size\": 13}}");
        assert!(filled.contains("\"bell\":\"system\""));
        let kept = with_default_bell("{\"terminal\": {\"bell\": \"off\"}}");
        assert!(!kept.contains("system"));
        let commented = with_default_bell("{\n // note\n \"terminal\": {}\n}");
        assert!(commented.contains("\"bell\":\"system\""));
        let broken = "not json";
        assert_eq!(with_default_bell(broken), broken);
    }

    #[test]
    fn running_indicator_defaults_to_on_when_missing() {
        assert!(parse_running_indicator(
            "{\"terminal\": {\"font_size\": 13}}"
        ));
        assert!(parse_running_indicator("{}"));
        assert!(parse_running_indicator("not json"));
    }

    #[test]
    fn running_indicator_reads_the_boolean() {
        assert!(parse_running_indicator(
            "{\"terminal\": {\"running_indicator\": true}}"
        ));
        assert!(!parse_running_indicator(
            "{\"terminal\": {\"running_indicator\": false}}"
        ));
    }

    #[test]
    fn running_indicator_ignores_a_wrong_type() {
        assert!(parse_running_indicator(
            "{\"terminal\": {\"running_indicator\": \"off\"}}"
        ));
        assert!(parse_running_indicator(
            "{\"terminal\": {\"running_indicator\": 0}}"
        ));
        assert!(parse_running_indicator("{\"terminal\": 5}"));
    }
}
