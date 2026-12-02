# AGENTS.md

Vime is a Vietnamese Telex input method: a Rust workspace with a platform-independent engine and a Slint settings app. Windows has a working global keyboard hook; Linux is GUI-only because the input backend is deliberately deferred.

## Source of truth

- `README.md` (Vietnamese) is largely accurate for build/run/config.
- `VietIME-implementation-plan.md` is an older aspirational plan and does **not** describe this code. It mentions crates/tech that don't exist here (`vietime-core`, `vietime-ibus`, eframe/egui, zbus, `settings.json`, `xtask`, `cargo-deny`, `rust-toolchain.toml`). Trust `Cargo.toml` and `crates/`, not the plan.
- There is no CI, rustfmt/clippy/deny config, xtask, or pre-commit hook. Plain `cargo` commands only.

## Workspace boundaries

- `crates/vime-core` — pure Telex engine, no I/O, only `serde`. Public API: `Engine::{type_char, boundary, backspace, render, cancel_word, rebuild}` and `EngineConfig`.
- `crates/vime-config` — `Settings` <-> TOML persistence. Loads `%APPDATA%\vime\config.toml` (Linux: `~/.config/vime/config.toml`); unknown keys ignored, malformed files renamed to `.toml.bak`, saves are temp-file + rename.
- `crates/vime-windows` — `cfg(windows)`-only hook, `SendInput`/clipboard injection, tray icon, autostart. On other platforms it exposes no-ops so the workspace still builds.
- `crates/vime-linux` — intentionally a stub (`IMPLEMENTED == false`, phase 5). Do not add IBus/Fcitx5 unless asked.
- `crates/vime-gui` — Slint app; `ui/main.slint` is compiled by `build.rs`. On Windows the hook runs on a worker thread and Slint owns the main thread.

## Engine contract (easy to get wrong)

- Feed **only ASCII alphabetic** chars to `type_char`. For any other key: call `boundary()`, apply its `Step`, then insert the literal char yourself. `type_char(non-letter)` delegates to `boundary()` and does not include the key in `text`.
- Apply a `Step` as: delete `backspace` chars before the caret, append `text`, and swallow the original key only when `consumed` is true.
- `boundary()` is what flushes macro expansion and English auto-restore. `backspace()` replays from the raw key history, so diacritics are recomputed correctly.
- Defaults: modern tone, auto-restore on, macros on with built-ins from `engine.rs::default_shortcuts()`. `Settings::default()` derives its macro list from that function, so keep both in sync.

## Commands

```bash
cargo test --workspace
cargo test -p vime-core --test engine_tests basic_words   # one test
cargo test -p vime-core --test telex_corpus               # 30,336-row corpus
cargo run -p vime-gui
cargo build --release -p vime-gui
```

- Needs Rust >= 1.88 (resolved Slint 1.19/fontique). `Cargo.toml` says `slint = "1.8"`, but `Cargo.lock` resolves 1.19.1.
- `.cargo/config.toml` sets `RUST_FONTCONFIG_DLOPEN=1`, so Linux builds need no fontconfig headers/pkg-config.
- Behavior tests live in `crates/vime-core/tests/engine_tests.rs`; its `Screen` type simulates a real text field, so add engine behavior tests there.
- `telex_corpus.rs` asserts exactly 30,336 entries and forces traditional tone (`modern_tone = false`) because the GoNhanh data uses `hòa`/`thúy`.
- The `--target x86_64-pc-windows-gnu` checks are for cross-compiling from Linux with mingw-w64. On Windows, build natively.
- Icons are regenerated with `powershell -ExecutionPolicy Bypass -File crates/vime-gui/assets/generate-icons.ps1`; `build.rs` embeds `assets/vime.ico` on Windows only.

## Windows gotchas

- `Settings.toggle_hotkey` is persisted and shown in the UI but **not wired**: `crates/vime-windows/src/hook.rs` hardcodes Alt+Z.
- The hook ignores its own injected input via `LLKHF_INJECTED`. `VIME_DEBUG_LOG=1` (or a path) logs to `%TEMP%\vime-hook.log`; `VIME_DEBUG_ACCEPT_INJECTED=1` accepts only synthetic input tagged with `TEST_MARKER` (`0x56494D45`).
- The hook cancels the current word and passes keys through when Ctrl/Win is held or Vime's own window is foreground. A new backend should mirror this.
- Closing the window hides to the tray; `--minimized` starts hidden. Tray, window icon, autostart (`HKCU\...\Run`) and global typing are Windows-only.

## Conventions

- User-facing UI text and `README.md` are Vietnamese; comments and identifiers are English. Keep new UI strings Vietnamese.
- Embedded dictionaries and the Telex corpus come from GoNhanh (BSD-3-Clause); attribution lives in `THIRD_PARTY_NOTICES.md`. Preserve it when touching `crates/vime-core/src/data/` or `tests/data/`.
