//! Opt-in tracing for the keyboard hook.
//!
//! Set `VIME_DEBUG_LOG=1` (or a file path) before launching the app to record
//! every decision the hook makes. `VIME_DEBUG_ACCEPT_INJECTED=1` also lets
//! synthetic input (normally ignored to avoid feedback loops) through, which is
//! only useful when testing the backend from a script.

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::LazyLock;

static ENABLED: LazyLock<bool> = LazyLock::new(|| std::env::var_os("VIME_DEBUG_LOG").is_some());
static ACCEPT_INJECTED: LazyLock<bool> =
    LazyLock::new(|| std::env::var_os("VIME_DEBUG_ACCEPT_INJECTED").is_some());

pub fn accept_injected() -> bool {
    *ACCEPT_INJECTED
}

/// Marker `dwExtraInfo` used by scripted keystrokes so the hook can process
/// them during testing while still ignoring its own synthetic input.
pub const TEST_MARKER: usize = 0x5649_4D45; // "VIME"

pub fn log(args: std::fmt::Arguments<'_>) {
    if !*ENABLED {
        return;
    }
    let path = match std::env::var("VIME_DEBUG_LOG") {
        Ok(value) if !value.is_empty() && value != "1" => std::path::PathBuf::from(value),
        _ => std::env::temp_dir().join("vime-hook.log"),
    };
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let elapsed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let _ = writeln!(file, "[{elapsed}] {args}");
    }
}
