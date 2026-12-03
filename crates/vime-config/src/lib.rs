//! Persistent settings for Vime.
//!
//! Settings are stored as TOML in the platform configuration directory:
//!
//! * Linux: `~/.config/vime/config.toml`
//! * Windows: `%APPDATA%\vime\config.toml`
//!
//! The file is intentionally human-editable, and unknown keys are ignored so
//! that downgrading does not destroy a newer configuration.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use vime_core::shortcut::Shortcut;
use vime_core::EngineConfig;

/// Tone-mark placement style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToneStyle {
    /// `hoà`, `thuý` (default in most modern inputs).
    Modern,
    /// `hòa`, `thúy` (traditional style).
    Traditional,
}

impl Default for ToneStyle {
    fn default() -> Self {
        Self::Modern
    }
}

/// Hotkey that toggles Vietnamese input on and off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToggleHotkey {
    /// Ctrl + Left Shift (toggles when the combination is released without any
    /// other key pressed in between, like the Windows language switcher).
    CtrlShift,
    /// Alt + Z.
    AltZ,
}

impl Default for ToggleHotkey {
    fn default() -> Self {
        Self::AltZ
    }
}

impl ToggleHotkey {
    /// Human-readable label for the tray tooltip and the settings UI.
    pub fn label(self) -> &'static str {
        match self {
            Self::CtrlShift => "Ctrl + Shift trái",
            Self::AltZ => "Alt + Z",
        }
    }
}

/// A single macro row, kept flat for easy TOML editing.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MacroEntry {
    pub trigger: String,
    pub replacement: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub immediate: bool,
}

fn default_true() -> bool {
    true
}

impl From<&MacroEntry> for Shortcut {
    fn from(entry: &MacroEntry) -> Self {
        Shortcut {
            trigger: entry.trigger.clone(),
            replacement: entry.replacement.clone(),
            condition: if entry.immediate {
                vime_core::MacroCondition::Immediate
            } else {
                vime_core::MacroCondition::OnWordBoundary
            },
            case_mode: vime_core::CaseMode::MatchCase,
            enabled: entry.enabled,
        }
    }
}

impl From<&Shortcut> for MacroEntry {
    fn from(sc: &Shortcut) -> Self {
        Self {
            trigger: sc.trigger.clone(),
            replacement: sc.replacement.clone(),
            enabled: sc.enabled,
            immediate: sc.condition == vime_core::MacroCondition::Immediate,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Master switch (tray toggle). Persisted so the last state survives a
    /// restart.
    pub enabled: bool,
    pub tone_style: ToneStyle,
    pub auto_restore: bool,
    /// Undo priority: keep a double-tap correction (`hí` + `s` -> `his`) even
    /// when the raw keys form an English word. Set to false to prefer the raw
    /// keys (`hiss` stays `hiss`).
    pub restore_priority: bool,
    pub macros_enabled: bool,
    /// Hotkey used to toggle Vietnamese input.
    pub toggle_hotkey: ToggleHotkey,
    /// Replace characters in browser address bars with a single selection
    /// edit (`Shift+Left` + text) instead of a burst of backspaces. Chromium's
    /// omnibox keeps its inline autocompletion selected, which makes plain
    /// backspaces duplicate letters (`base` -> `baase`).
    pub fix_browser_omnibox: bool,
    /// Start the backend automatically when the user logs in.
    pub autostart: bool,
    /// Show the current VI/EN mode in the tray tooltip.
    pub show_tray_indicator: bool,
    pub macros: Vec<MacroEntry>,
}

impl Default for Settings {
    fn default() -> Self {
        let engine = EngineConfig::default();
        Self {
            enabled: true,
            tone_style: ToneStyle::Modern,
            auto_restore: engine.auto_restore,
            restore_priority: engine.restore_priority,
            macros_enabled: engine.macros_enabled,
            toggle_hotkey: ToggleHotkey::default(),
            fix_browser_omnibox: true,
            autostart: false,
            show_tray_indicator: true,
            macros: engine.shortcuts.iter().map(MacroEntry::from).collect(),
        }
    }
}

impl Settings {
    /// Build the engine configuration described by these settings.
    pub fn engine_config(&self) -> EngineConfig {
        EngineConfig {
            modern_tone: self.tone_style == ToneStyle::Modern,
            auto_restore: self.auto_restore,
            restore_priority: self.restore_priority,
            macros_enabled: self.macros_enabled,
            shortcuts: self.macros.iter().map(Shortcut::from).collect(),
        }
    }

    /// Load settings, falling back to defaults when the file is missing or
    /// malformed. A malformed file is renamed to `config.toml.bak` so the user
    /// can recover it.
    pub fn load_or_default() -> Self {
        match Self::load() {
            Ok(Some(settings)) => settings,
            Ok(None) => Self::default(),
            Err(err) => {
                eprintln!("vime: could not read config: {err}");
                Self::default()
            }
        }
    }

    /// Load settings from the default location.
    pub fn load() -> io::Result<Option<Self>> {
        let path = default_path();
        if !path.exists() {
            return Ok(None);
        }
        let text = fs::read_to_string(&path)?;
        match toml::from_str(&text) {
            Ok(settings) => Ok(Some(settings)),
            Err(err) => {
                let backup = path.with_extension("toml.bak");
                let _ = fs::rename(&path, &backup);
                Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("invalid TOML (backed up to {}): {err}", backup.display()),
                ))
            }
        }
    }

    /// Write settings to the default location, creating parent directories.
    pub fn save(&self) -> io::Result<()> {
        let path = default_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(self)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        // The daemon and the settings window are separate processes and may
        // save at the same time; a per-process temp name keeps one from
        // clobbering the other's half-written file. The rename itself is
        // atomic, so readers always see a complete config.
        let tmp = path.with_extension(format!("toml.{}.tmp", std::process::id()));
        if let Err(err) = fs::write(&tmp, text) {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        fs::rename(&tmp, &path)?;
        Ok(())
    }
}

/// Default config file path.
pub fn default_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("vime")
        .join("config.toml")
}

/// Load settings from an explicit path (used by tests and the CLI).
pub fn load_from(path: &Path) -> io::Result<Settings> {
    let text = fs::read_to_string(path)?;
    toml::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let dir = std::env::temp_dir().join(format!("vime-config-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");

        let mut settings = Settings::default();
        settings.tone_style = ToneStyle::Traditional;
        settings.auto_restore = false;
        settings.restore_priority = true;
        settings.toggle_hotkey = ToggleHotkey::CtrlShift;
        settings.macros.push(MacroEntry {
            trigger: "test".into(),
            replacement: "kiểm tra".into(),
            enabled: true,
            immediate: true,
        });

        let text = toml::to_string_pretty(&settings).unwrap();
        fs::write(&path, text).unwrap();

        let loaded = load_from(&path).unwrap();
        assert_eq!(loaded.tone_style, ToneStyle::Traditional);
        assert!(!loaded.auto_restore);
        assert!(loaded.restore_priority);
        assert_eq!(loaded.toggle_hotkey, ToggleHotkey::CtrlShift);
        assert_eq!(loaded.macros.len(), settings.macros.len());
        assert_eq!(loaded.macros.last().unwrap().trigger, "test");
        assert_eq!(loaded.engine_config().modern_tone, false);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn defaults_are_valid() {
        let settings = Settings::default();
        let cfg = settings.engine_config();
        assert!(cfg.modern_tone);
        assert!(cfg.auto_restore);
        assert!(settings.fix_browser_omnibox);
        assert!(!cfg.shortcuts.is_empty());
    }
}
