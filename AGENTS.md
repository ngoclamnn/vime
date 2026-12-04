# AGENTS.md

Vime is a Vietnamese Telex input method: a Rust workspace with a platform-independent engine and a Slint settings app. Windows has a working global keyboard hook; Linux is GUI-only because the input backend is deliberately deferred.

## Source of truth

- `README.md` (Vietnamese) is largely accurate for build/run/config.
- `VietIME-implementation-plan.md` is an older aspirational plan and does **not** describe this code. It mentions crates/tech that don't exist here (`vietime-core`, `vietime-ibus`, eframe/egui, zbus, `settings.json`, `xtask`, `cargo-deny`, `rust-toolchain.toml`). Trust `Cargo.toml` and `crates/`, not the plan.
- There is no CI, rustfmt/clippy/deny config, xtask, or pre-commit hook. Plain `cargo` commands only.

## Workspace boundaries

- `crates/vime-core` — pure Telex engine, no I/O, only `serde`. Public API: `Engine::{type_char, boundary, backspace, render, cancel_word, undo_word, rebuild}` and `EngineConfig`.
- `crates/vime-config` — `Settings` <-> TOML persistence. Loads `%APPDATA%\vime\config.toml` (Linux: `~/.config/vime/config.toml`); unknown keys ignored, malformed files renamed to `.toml.bak`, saves are temp-file + rename.
- `crates/vime-windows` — `cfg(windows)`-only hook, `SendInput` Unicode injection, autostart, and the named-object IPC (`ipc.rs`) plus message pump (`message_loop.rs`) shared by Vime's two processes. On other platforms it exposes no-ops so the workspace still builds.
- `crates/vime-linux` — intentionally a stub (`IMPLEMENTED == false`, phase 5). Do not add IBus/Fcitx5 unless asked.
- `crates/vime-gui` — Slint app; `ui/main.slint` is compiled by `build.rs`. The same binary has two roles: `--minimized`/`--daemon` runs the background daemon (`src/daemon.rs`: hook thread + tray + config poller) with no Slint window; any other launch opens the short-lived settings window. Closing it exits that process. Slint is built with `default-features = false` + only the winit software renderer: no femtovg/OpenGL, no accessibility/UIA and no Slint tray (the tray comes from `tray-icon`). Keep it that way unless the UI grows enough to need GPU rendering.
- The settings window is **frameless** (`no-frame: true`): the gold header is the title bar. `WindowMoveArea` (behind the header content) drags the window, the two drawn caption buttons minimize/close it, and minimize has no toolkit API — it goes through `vime_windows::minimize_window` (Win32 `ShowWindow`). The window keeps a fixed size (Slint treats `width`/`height` as min=max), so there is no resize border. `vime_windows::apply_window_chrome` asks DWM for the Windows 11 look (`DWMWA_WINDOW_CORNER_PREFERENCE` = rounded, `DWMWA_BORDER_COLOR` = warm hairline); both need Win11 22H2+, so they are best-effort.

## Engine contract (easy to get wrong)

- Feed **only ASCII alphabetic** chars to `type_char`. For any other key: call `boundary()`, apply its `Step`, then insert the literal char yourself. `type_char(non-letter)` delegates to `boundary()` and does not include the key in `text`.
- Apply a `Step` as: delete `backspace` chars before the caret, append `text`, and swallow the original key only when `consumed` is true.
- `boundary()` is what flushes macro expansion and English auto-restore. The
  restore decision is driven by `is_valid_word()` (the same gate that allows
  transformations) before any dictionary heuristic: a rendering that is not a
  valid syllable is always reverted to the raw keys, except a vowel-less `đ`
  shorthand (`ddc` -> `đc`, `ddt` -> `đt`), which is deliberate.
- `backspace()` replays from the raw key history, so diacritics are recomputed
  correctly.
- Cutoffs: the word buffer is capped at `MAX_WORD_CHARS` (32). Past the cap the
  engine abandons the word (the screen keeps what is already rendered) and every
  further key passes through literally, so long runs, key repeat and pastes are
  never rewritten.
- Defaults: modern tone, auto-restore on, macros on with built-ins from `engine.rs::default_shortcuts()`. `Settings::default()` derives its macro list from that function, so keep both in sync.

## Commands

```bash
cargo test --workspace
cargo test -p vime-core --test engine_tests basic_words   # one test
cargo test -p vime-core --test telex_corpus               # 13,555-row corpus
cargo run -p vime-gui
cargo build --release -p vime-gui
```

- Needs Rust >= 1.88 (resolved Slint 1.19/fontique). `Cargo.toml` says `slint = "1.8"`, but `Cargo.lock` resolves 1.19.1.
- `.cargo/config.toml` sets `RUST_FONTCONFIG_DLOPEN=1`, so Linux builds need no fontconfig headers/pkg-config.
- Behavior tests live in `crates/vime-core/tests/engine_tests.rs`; its `Screen` type simulates a real text field, so add engine behavior tests there.
- `telex_corpus.rs` asserts exactly 13,555 entries and forces traditional tone (`modern_tone = false`) because the generated corpus uses the `hòa`/`thúy` placement. The corpus, both dictionaries and the generator live in `crates/vime-core/data-src/` (`node crates/vime-core/data-src/generate.mjs` regenerates them; update the count in `telex_corpus.rs` afterwards).
- The `--target x86_64-pc-windows-gnu` checks are for cross-compiling from Linux with mingw-w64. On Windows, build natively.
- Icons are regenerated with `powershell -ExecutionPolicy Bypass -File crates/vime-gui/assets/generate-icons.ps1`; `build.rs` embeds `assets/vime.ico` on Windows only.

## Windows gotchas

- `Settings.toggle_hotkey` is persisted and applied by `vime_windows::apply_settings`; the daemon reloads it when the settings window saves. `hook.rs` maps it to `TOGGLE_HOTKEY` (Alt+Z or Ctrl+Shift).
- Chromium browsers keep their address bar's inline autocompletion selected, so a plain Backspace deletes that suggestion instead of the character the engine wants to replace (`base` -> `baase`). With `Settings.fix_browser_omnibox` (default on) `hook.rs::replacement_plan` replaces such text with `Shift+Left` + text in a single edit; every other window keeps the plain backspace path. Detection is by foreground process image name (`CHROMIUM_BROWSERS`), cached per HWND/PID.
- The hook ignores its own injected input via `LLKHF_INJECTED`. There is no debug logging (removed on privacy grounds); `VIME_DEBUG_ACCEPT_INJECTED=1` accepts only synthetic input tagged with `TEST_MARKER` (`0x56494D45`) for scripted testing.
- The hook cancels the current word and passes keys through when Ctrl/Win is held or Vime's own window is foreground. The settings window is a separate process, so "own" is detected by comparing the foreground process image path with the current executable (`is_own_foreground`), cached per HWND/PID. A new backend should mirror this.
- Two processes per session: the daemon owns the hook, tray and `Local\` mutex/events; the settings window is short-lived. They share only `config.toml` (atomic temp-file + rename) plus named events in `vime-windows/src/ipc.rs` (`vime-config-changed`, `vime-settings-activate`, `vime-quit`). Closing the settings window exits that process; `--minimized`/`--daemon` starts the daemon hidden. Tray, window icon, autostart (`HKCU\...\Run`) and global typing are Windows-only.

## Conventions

- User-facing UI text and `README.md` are Vietnamese; comments and identifiers are English. Keep new UI strings Vietnamese.
- The English dictionary derives from SCOWL (levels 10–40, MIT-like notice in `THIRD_PARTY_NOTICES.md`); the Vietnamese dictionary is compiled from `crates/vime-core/data-src/vi-dict.txt`. Keep the SCOWL notice when touching `crates/vime-core/src/data/english_words.txt`, and regenerate data only through `data-src/generate.mjs`.
