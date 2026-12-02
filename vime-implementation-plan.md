# Vime — Cross-Platform Vietnamese Typing Tool (Rust + Slint)
## Implementation Plan for Coding Agent

---

## 1. Project Overview & Goals

**Vime** is a fast, lightweight, cross-platform Vietnamese typing tool (Input Method) supporting **Windows** and **Linux**, written in **Rust** with a **Slint** GUI.

### Core Feature Scope
- **Input Method**: Telex (with flexible modifier ordering, `w` → `ư`, double-key revert, `z` tone removal).
- **Vietnamese Linguistics & Phonology** (based on `gonhanh.org` Vietnamese Language System spec):
  - Full 43 valid vowel combination matrix (29 diphthongs + 14 triphthongs).
  - Phonotactic & orthographic validation (`c/k/q`, `g/gh`, `ng/ngh`, final stop consonant tone restrictions `-p/-t/-c/-ch` only with sắc/nặng, vowel + final restrictions).
  - **Old vs. New Tone Placement** (`hòa/hoà`, `hòe/hoè`, `thúy/thuý`, context-aware `ua` / `qu` / `gi`).
  - Ethnic minority word exceptions (`Đắk Lắk`, `Búk`, `Krông`).
- **Smart English Auto-Restore**:
  - Pre-transformation validation (reject invalid initials/vowels like `clau`, `ou`, `ea`, `yo`).
  - Word-boundary auto-restore for English words triggered by Telex modifiers (`text`, `expect`, `water`, `their`, `pair`, `raw`, `fix`, `risk`, `looks`, `-ing` + tone, `off`/`offline` double-f preservation).
- **Abbreviations / Macros (Gõ tắt)**:
  - Immediate or word-boundary expansion.
  - Case-matching mode (`vn` → `Việt Nam`, `VN` → `VIỆT NAM`) or exact mode.
- **OS Integration**:
  - **Windows**: Low-level keyboard hook (`WH_KEYBOARD_LL`) + Smart text replacement (Backspace + `SendInput` Unicode / Clipboard fallback).
  - **Linux**: Native **IBus** and/or **Fcitx5** engine integration (using preedit/commit or surrounding text replacement, plus D-Bus communication with the Slint settings app).
- **GUI & System Tray**:
  - Built with **Slint** (`slint` crate) + system tray (`tray-icon` / `ksni` on Linux).
  - Toggle Vietnamese/English via hotkey (e.g., `Ctrl+Shift` or `Alt+Z`), configure tone placement style, auto-restore, macros, and startup behavior.

---

## 2. Workspace Architecture

Use a Cargo workspace separating the pure-Rust typing engine from OS-specific adapters and the GUI:

```text
vime/
├── Cargo.toml                  # Workspace root
├── crates/
│   ├── vime-core/              # Pure Rust core typing engine (zero OS dependencies)
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── buffer.rs       # 32-char circular syllable buffer & state tracking
│   │   │   ├── constants.rs    # Initials, finals, Unicode lookup tables (146 chars)
│   │   │   ├── vowel_matrix.rs # 43 valid diphthong/triphthong patterns & tone positions
│   │   │   ├── syllable.rs     # (C1)(G)V(C2) parser (qu, gi, glides o/u)
│   │   │   ├── validation.rs   # 6 validation rules + phonotactic constraints
│   │   │   ├── telex.rs        # Telex 7-stage pipeline, w-as-vowel, double-key revert
│   │   │   ├── restore.rs      # English pattern detector & auto-restore on word boundary
│   │   │   ├── shortcut.rs     # Macro / abbreviation expansion table
│   │   │   └── config.rs       # EngineConfig (modern_tone, auto_restore, shortcuts_enabled)
│   │   └── tests/              # Comprehensive unit tests (Telex, edge cases, English words)
│   │
│   ├── vime-config/            # Shared configuration & IPC between GUI and IME backend
│   │   └── src/
│   │       ├── lib.rs          # TOML/JSON config persistence (dirs::config_dir)
│   │       └── ipc.rs          # Cross-platform IPC / D-Bus / Named Pipe sync
│   │
│   ├── vime-windows/           # Windows platform backend
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── hook.rs         # WH_KEYBOARD_LL hook & key state tracking
│   │       ├── injector.rs     # Smart Backspace + SendInput (KEYEVENTF_UNICODE) & Clipboard
│   │       └── app_detect.rs   # Per-app smart injection profile & active window tracking
│   │
│   ├── vime-linux/             # Linux platform backend (IBus / Fcitx5)
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── ibus_engine.rs  # IBus Engine DBus service (org.freedesktop.IBus.Engine)
│   │   │   └── main.rs         # ibus-engine-vime binary
│   │   └── data/
│   │       └── vime.xml        # IBus component registration descriptor
│   │
│   └── vime-gui/               # Slint GUI & System Tray application
│       ├── build.rs            # slint_build::compile("ui/main.slint")
│       ├── ui/
│       │   ├── main.slint      # Main settings window (General, Macros, About)
│       │   └── theme.slint     # Colors, typography, reusable components
│       └── src/
│           ├── main.rs         # App entrypoint, tray loop, hotkey listener
│           └── tray.rs         # System tray icon (VI/EN indicator) & context menu
```

---

## 3. Core Engine Specification (`vime-core`)

### 3.1 Data Structures
- **`CharNode`**:
  - `raw_key: char` (original key pressed)
  - `base: char` (lowercase base character: `a, e, i, o, u, y, d, ...`)
  - `caps: bool` (uppercase flag)
  - `diacritic: Diacritic` (`None`, `Circumflex` `^`, `Horn` `ʼ`, `Breve` `˘`, `Stroke` `đ`)
  - `tone: Tone` (`Ngang`, `Sac` `s`, `Huyen` `f`, `Hoi` `r`, `Nga` `x`, `Nang` `j`)
- **`Buffer`**:
  - Stores active word `Vec<CharNode>` (up to 32 chars) plus `raw_history: String` (exact sequence of keys typed for accurate English auto-restore and `ff` preservation).
  - Tracks `last_transform: Option<TransformEvent>` for double-key revert (`aa` → `â`, `aaa` → `aa`; `ss` → `as`; `ww` → `w`; `dd` → `dd`).
- **`EngineAction` (Output of `process_key`)**:
  - `PassThrough`: Let OS handle the keystroke normally.
  - `Replace { backspace_count: u8, text: String }`: Delete `backspace_count` characters and commit `text`.
  - `Preedit { text: String }` / `Commit { text: String }`: Used by Linux IBus mode when preedit is active.

### 3.2 Syllable Parser `(C₁)(G)V(C₂)`
1. **Initial Consonant (`C₁`)**:
   - Single (16): `b, c, d, g, h, k, l, m, n, p, q, r, s, t, v, x` (plus `đ`).
   - Digraphs (11): `ch, gh, gi, kh, kr, ng, nh, ph, qu, th, tr` (`kr` for ethnic minority names like `Krông`).
   - Trigraph (1): `ngh`.
   - Special disambiguation:
     - `qu` + vowel → `qu` is initial (`u` is not nucleus).
     - `gi` + vowel → `gi` is initial; `gi` alone or `gi` + consonant (`gìn`, `giữ`) → `g` is initial, `i` is vowel nucleus.
2. **Glide (`G`) & Vowel Nucleus (`V`)**:
   - Validate vowel sequences strictly against the **43-Pattern Consolidated IME Matrix** (Section 7.6.1 of the reference doc):
     - **29 Diphthongs**: `ai, ao, au, ay, âu, ây, eo, êu, ia, iê, iu, oa, oă, oe, oi, ôi, ơi, ua (open), ua (after q), ua+C, uâ, uê, ui, uô, uy, ưa, ưi, ươ, ưu, yê`.
     - **14 Triphthongs**: `iêu, yêu, oai, oay, oeo, uây, uôi, uya, ươi, ươu, uyê, uyu, uêu, oao`.
     - Special exception (#133): `huơ`, `khuơ` (only `o` takes horn `ơ`).
3. **Final Consonant (`C₂`)**:
   - Single: `c, k, m, n, p, t` (plus semi-vowels `i, y, o, u` handled in diphthong/triphthong matrix; `k` allowed for `Đắk Lắk`, `Búk`).
   - Double: `ch, ng, nh`.

### 3.3 Validation Rules (Pre-Transformation Gate)
Before applying any Telex tone/diacritic modifier, run the validation pipeline:
1. **Rule 1 (Has Vowel)**: Buffer must contain at least one vowel (except `d`+`d` → `đ` and standalone `w` → `ư`).
2. **Rule 2 (Valid Initial)**: Initial consonant must be empty or in `VALID_INITIALS`. Rejects English clusters (`bl, cl, fl, br, cr, dr, fr, gr, pr, st, sp, str...`).
3. **Rule 3 (Full Parse)**: `initial + glide + vowel + final == buffer.len()`.
4. **Rule 4 (Orthographic Spelling)**:
   - `c` cannot precede `e, ê, i, y` (must be `k`).
   - `k` cannot precede `a, ă, â, o, ô, ơ, u, ư` (excluding ethnic minority `kr`).
   - `g` cannot precede `e, ê` (`gh`); `gh` cannot precede `a, o, u`.
   - `ng` cannot precede `e, ê, i` (`ngh`); `ngh` cannot precede `a, o, u`.
5. **Rule 5 (Valid Final & Phonotactics)**:
   - Final stops (`p, t, c, ch`) **only** allow `Sac` (`s`) or `Nang` (`j`) tones (or temporary `Ngang` while typing before tone key). Reject `Huyen` (`f`), `Hoi` (`r`), `Nga` (`x`) on stop finals.
   - `-ch` only after `a, ă, ê, i`.
   - `-nh` only after `a, ă, ê, i, y`.
   - `-ng` cannot follow `e, ê`.
6. **Rule 6 (Inclusion Vowel Matrix & Invalid Diphthong Blocking)**:
   - Consecutive vowels must belong to `VALID_VOWEL_PAIRS` (including Telex intermediate pairs `[E,I]`, `[A,A]`, `[E,E]`, `[O,O]`). Rejects `ea` (`search`), `ou` (`you`), `yo` (`your`).
   - **Invalid Diphthong Blocking**: If `V1` already carries a tone mark and `V2 != V1`, do not apply circumflex to `V2` (e.g., `tafoo` → `tàoo`, not `taồ`; `mufaa` → `mùaa`, whereas `ddense` → `đến` is valid because `e == e`).
   - **Already-Modified Vowel Rule (#312)**: If a vowel already has a diacritic (`ư, â, ă, ơ, ê, ô`), pressing the base vowel key again appends a raw vowel instead of applying circumflex (`chuwaa` → `chưaa`).

### 3.4 Telex 7-Stage Pipeline
On every key event:
1. **Stage 1 — Stroke (`d` → `đ`)**: Scan buffer for un-stroked `d` (even across vowels, e.g., `dod` → `đo`). Second `d` reverts to `dd`.
2. **Stage 2 — Diacritic Modifiers (`aa, ee, oo, aw, ow, uw`)**:
   - Handle `uo` + `w` compound → `ươ` (both `u` and `o` receive horn, e.g., `duocw` / `duowc` → `dươc`).
   - Reposition existing tone mark if diacritic changes the nucleus priority.
3. **Stage 3 — Tone Marks (`s, f, r, x, j`)**:
   - Determine target vowel index using the 43-pattern matrix and `Config::modern_tone`:
     - **Old style (`modern_tone = false`)**: `hòa, hòe, thúy` (tone on first vowel in open `oa, oe, uy`).
     - **New style (`modern_tone = true`)**: `hoà, hoè, thuý` (tone on second vowel in `oa, oe, uy`).
     - **`ua` context rules**: Open syllable `mua` → tone on `u` (`mùa`); after `q` (`qua`) → tone on `a` (`quà`); with final consonant (`chuẩn`) → tone on `â`/`a`.
4. **Stage 4 — Remove (`z`)**:
   - Removes active tone mark or diacritic; if none exist, appends literal `'z'`.
5. **Stage 5 — `W` as Vowel (`w` → `ư`)**:
   - Standalone `w` → `ư` or after valid initial (`nhw` → `như`), rejected after invalid initial (`kw` → `kw`). Double `ww` reverts to `w`.
6. **Stage 6 — Normal Letter**:
   - Push to buffer; if a final consonant is added to a diphthong, automatically re-evaluate tone position (e.g., `hòa` + `n` → `hoàn`).
7. **Stage 7 — Word Boundary (`Space`, `Enter`, Punctuation)**:
   - First check **English Auto-Restore** rules.
   - Next check **Word-Boundary Shortcuts/Macros**.
   - Clear buffer.

### 3.5 English Auto-Restore Engine (`restore.rs`)
Triggered during typing or at word boundaries when Telex modifiers accidentally mutate English words:
1. **Modifier + Non-Sonorant Consonant**: e.g., `text` (`x`+`t`), `expect` (`x`+`p`). (Keep Vietnamese if modifier is followed by sonorants `m, n, ng, nh` like `làm`).
2. **`W` Initial + Consonant**: `water`, `window`, `world` → restore to `raw_history` (keep `ưng`, `ưn`).
3. **`EI` Vowel Pair + Modifier**: `their`, `weird` → restore.
4. **`P` Initial + `AI` + Modifier**: `pair` → restore.
5. **`W` at Word End**: `raw`, `law`, `saw` → restore.
6. **`F` Initial**: `fix`, `file`, `focus` → restore.
7. **Modifier + `K` Ending**: `risk`, `disk`, `task`, `desk` → restore (keep ethnic minority words with `B`, `L`, `Đ` + `ă`/`u` + `k` like `Đắk`, `Lắk`, `Búk`).
8. **Double Vowel + Tone + Non-Vietnamese Final**: `looks`, `took` → restore.
9. **Invalid Rhyme `-ing` + Tone**: `things` (`thíng`), `kings` (`kíng`) → restore.
10. **Uncommon Single-Vowel Words**: `ò` (`of`), `ì` (`if`) → restore (keep `à`, `ồ`, `ừ`, `ờ`).
11. **Circumflex Without Final from Double Vowel**: `sê` (`see`), `tê` (`tee`) → restore (keep `bê`, `mê`, `lê`, `kê`, `dê`, `hê`).
12. **Double-F Preservation**: `off`, `offline` → ensure raw `ff` is restored without collapsing.

---

## 4. Platform Integration Design

### 4.1 Windows Backend (`vime-windows`)
- **Keyboard Hook**:
  - Set up `SetWindowsHookExW(WH_KEYBOARD_LL, ...)` on a dedicated high-priority message loop thread.
  - Ignore injected events (`LLKHF_INJECTED`) to prevent infinite feedback loops.
  - Reset buffer on mouse clicks (`WH_MOUSE_LL` left/right/middle click) or window focus changes (`SetWinEventHook` for `EVENT_SYSTEM_FOREGROUND`) and modifier shortcuts (`Ctrl+*`, `Alt+*`, `Win+*`, Arrow keys, Home/End/PageUp/PageDown).
- **Smart Text Injection (`injector.rs`)**:
  - **Primary Mode (Unicode SendInput)**: Batch `VK_BACK` keydowns/keyups followed by `KEYEVENTF_UNICODE` UTF-16 code units in a single `SendInput` call.
  - **Autocomplete / Chromium Fix**: Option to send an empty/dummy key or `VK_BACK` techniques for browser address bars and IDEs (VS Code, Chrome, Edge) where autocomplete selection swallows the first backspace.
  - **Clipboard Fallback Mode**: For legacy applications that drop rapid `KEYEVENTF_UNICODE` packets, save current clipboard, place replacement string in clipboard, send `Shift+Insert` / `Ctrl+V`, and restore clipboard asynchronously.

### 4.2 Linux Backend (`vime-linux` — IBus / Fcitx5)
- **IBus Engine (`ibus-engine-vime`)**:
  - Uses `zbus` (pure Rust async/blocking D-Bus crate) to implement `org.freedesktop.IBus.Engine` and `org.freedesktop.IBus.Factory`.
  - **Two selectable output modes in Linux**:
    1. **Preedit Mode (Recommended for Wayland & GTK/Qt)**: Displays active syllable as underlined preedit text (`update_preedit_text`) and commits (`commit_text`) on Space/punctuation/focus-out. Zero backspace glitches across all Wayland/X11 apps.
    2. **Surrounding Text / Forward-Keyevent Mode (Direct Commit)**: Commits every character immediately and uses `delete_surrounding_text` or `forward_key_event(XK_BackSpace)` when transforming characters.
  - Listens to config reload signals over D-Bus (`org.vime.ConfigChanged`) emitted by `vime-gui`.
- **Component Packaging**:
  - Provide `/usr/share/ibus/component/vime.xml` and a `--ibus` CLI flag so IBus can spawn the engine daemon automatically.

---

## 5. Slint GUI & System Tray (`vime-gui`)

### 5.1 System Tray & Global Hotkey
- **Tray Icon**:
  - Shows a distinct **VI** icon when Vietnamese mode is active and **EN** icon when bypassed.
  - Clicking the tray icon (or pressing the global toggle hotkey, default `Ctrl+Shift` or `Alt+Z`) toggles VI/EN mode immediately.
  - Tray menu items:
    - `Bật / Tắt Tiếng Việt (VI / EN)`
    - `Kiểu gõ: Telex`
    - `Bảng điều khiển (Settings)...`
    - `Thoát (Exit)`

### 5.2 Slint Settings Window (`ui/main.slint`)
Clean, modern native window divided into 3 tabs:
1. **General (Cài đặt chung)**:
   - Toggle: Enable Vietnamese typing (`Bật gõ Tiếng Việt`).
   - Hotkey selector: Switch VI/EN (`Ctrl + Shift`, `Alt + Z`, `Ctrl + Space`).
   - Tone placement style:
     - `Kiểu mới (hoà, hoè, thuý)` vs. `Kiểu cũ (hòa, hòe, thúy)`.
   - Smart features:
     - `Tự động khôi phục từ tiếng Anh (Auto-restore English words)`.
     - `Cho phép gõ tắt (Enable abbreviations/macros)`.
     - `Cho phép gõ tắt khi tắt tiếng Việt`.
2. **Abbreviations / Macros (Gõ tắt)**:
   - List view of trigger → replacement pairs (e.g., `vn` → `Việt Nam`, `ko` → `không`).
   - Add / Edit / Delete macro controls.
   - Options per macro: Trigger on word boundary vs. immediate; Match case vs. exact case.
3. **System / Advanced (Hệ thống)**:
   - Windows: Injection method (`Unicode SendInput` vs. `Clipboard`, `Fix Chromium/Browser address bar`).
   - Linux: IBus mode (`Preedit composition` vs. `Direct commit`).
   - `Khởi động cùng hệ thống (Run at startup)`.

---

## 6. Step-by-Step Implementation Phases for Coding Agent

### Phase 1: Workspace Setup & Core Linguistics (`vime-core`)
1. Initialize Cargo workspace with `crates/vime-core`, `crates/vime-config`, `crates/vime-windows`, `crates/vime-linux`, `crates/vime-gui`.
2. Implement `constants.rs` (146 precomposed Vietnamese Unicode characters, valid initials, valid finals, orthographic rules).
3. Implement `vowel_matrix.rs` encoding all 43 diphthong and triphthong patterns from Section 7.6.1 of the reference spec, including old vs. new tone placement indices and `ua`/`qu`/`gi` context rules.
4. Implement `syllable.rs` (`(C1)(G)V(C2)` parser) and `validation.rs` (the 6 validation rules + stop-final tone constraints + invalid diphthong blocking).

### Phase 2: Telex Pipeline, English Auto-Restore & Macros (`vime-core`)
1. Implement `buffer.rs` and `telex.rs` with the 7-stage processing pipeline:
   - Stroke (`dd` → `đ`, cross-vowel `dod` → `đo`).
   - Diacritics (`aa, ee, oo, aw, ow, uw`, `uo+w` → `ươ`, `huơ/khuơ` exception, #312 already-modified vowel rule).
   - Tone marks (`s, f, r, x, j`) + dynamic tone repositioning as more letters are typed.
   - Tone removal (`z`), standalone `w` → `ư`, and double-key revert (`aa, ss, ww, dd`).
2. Implement `restore.rs` covering all English auto-restore patterns (Sections 10.5 & 10.1–10.4 of reference docs).
3. Implement `shortcut.rs` for macro expansion with `Immediate` / `OnWordBoundary` and `Exact` / `MatchCase`.
4. **Verification Gate**: Write 150+ unit tests in `vime-core/tests/` verifying standard Vietnamese words, old/new tone placement, double-key reverts, ethnic minority words (`Đắk Lắk`, `Krông Búk`), and English words (`text`, `expect`, `water`, `their`, `pair`, `raw`, `fix`, `risk`, `looks`, `things`, `of`, `if`, `see`, `off`, `offline`, `search`, `you`, `metric`, `claus`).

### Phase 3: Configuration & Persistence (`vime-config`)
1. Define `AppConfig` struct serialized with `serde` + `toml` to `~/.config/vime/config.toml` (Linux) and `%APPDATA%\vime\config.toml` (Windows).
2. Include default macro table and atomic save/load helpers.

### Phase 4: Windows Platform Backend (`vime-windows`)
1. Add `windows-sys` dependency (`Win32_UI_Input_KeyboardAndMouse`, `Win32_UI_WindowsAndMessaging`, `Win32_System_DataExchange`).
2. Implement `hook.rs` (`WH_KEYBOARD_LL` & `WH_MOUSE_LL`), mapping virtual keycodes (`VK_A`..`VK_Z`, `VK_BACK`, `VK_SPACE`, punctuation) and shift/caps-lock states to `vime_core::Engine`.
3. Implement `injector.rs` using batched `SendInput` (`VK_BACK` + `KEYEVENTF_UNICODE`) with `LLKHF_INJECTED` guard and optional clipboard fallback.

### Phase 5: Linux Platform Backend (`vime-linux`)
1. Implement the IBus Engine service using `zbus` (`org.freedesktop.IBus.Engine`), translating X11/IBus keysyms (`IBUS_KEY_a`..`IBUS_KEY_z`, `IBUS_KEY_BackSpace`, `IBUS_KEY_space`) into `vime_core::Engine` calls.
2. Support both Preedit composition mode (`UpdatePreeditText` / `CommitText`) and surrounding-text replacement mode.
3. Generate `vime.xml` component definition and install/dev registration script for Linux testing.

### Phase 6: Slint GUI & System Tray (`vime-gui`)
1. Design `ui/main.slint` with tabs for General Settings, Abbreviations/Macros, and System Preferences.
2. Connect Slint callbacks to `vime-config` and platform backends (direct shared state on Windows; D-Bus config signal on Linux).
3. Integrate system tray icon (`tray-icon` / `ksni`) showing live `VI` / `EN` badge and global toggle hotkey.

---

## 7. Testing & Acceptance Criteria

- **Core Unit Tests (`cargo test -p vime-core`)**:
  - 100% pass on all 43 vowel combinations across all 5 tone marks.
  - Old vs. New tone placement toggle accurately switches `hòa` ↔ `hoà`, `hòe` ↔ `hoè`, `thúy` ↔ `thuý`.
  - Typing English sentences mixed with Vietnamese without switching mode preserves English words (`"Tôi đang code function text expect water their offline ở Đắk Lắk"`).
  - Double-key revert accurately restores raw keys (`"aaa"` → `"aa"`, `"ass"` → `"as"`, `"ww"` → `"w"`, `"ddd"` → `"dd"`).
- **Platform Tests**:
  - **Windows**: Smooth typing in Notepad, browsers (Chrome/Edge address bar & Google Docs), VS Code, and Office apps with zero dropped characters.
  - **Linux**: Seamless typing under Wayland and X11 via IBus across GTK, Qt, Electron, and terminal apps.
  - **GUI**: Slint settings window opens from system tray, saves settings & macros to `config.toml`, and updates engine behavior immediately.
