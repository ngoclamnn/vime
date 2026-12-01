# VietIME — Implementation Plan (Rust, from scratch)

This plan rebuilds VietIME in Rust: a privacy-first Vietnamese input method (Telex and VNI for
Ubuntu 24.04/GNOME through IBus and for Windows 10/11 through a user-level keyboard-hook service.

The behaviour to reproduce is specified in [typing-rules.md](typing-rules.md), which is authoritative.
[architecture.md](architecture.md) and [security.md](security.md) describe the current Python
implementation. Their contracts (key handling, privacy, install layout) carry over; the mechanisms change
as described below. Where this plan and `typing-rules.md` disagree, `typing-rules.md` wins.

---

## 0. Key decisions

| Topic | Decision | Why / alternative |
| --- | --- | --- |
| Toolchain | Stable Rust, edition 2021, MSRV 1.80 (`std::sync::LazyLock`); pinned in `rust-toolchain.toml` | – |
| Core engine | `vietime-core` crate: **zero dependencies**, `#![forbid(unsafe_code)]`, no I/O | Pure, deterministic, works for both front ends and fuzzing |
| Unicode | Precomposed lookup table in the core (output is NFC by construction); `unicode-normalization` only as a dev-dependency to verify it | Keeps the core free of dependencies |
| IBus integration | Implement the IBus engine D-Bus protocol directly with **`zbus`**; **no** `ibus` crate | Rust has no maintained IBus bindings. Alternative: FFI to `libibus` + GObject subclassing with `glib`/`gobject-sys`, which is heavier and needs `unsafe` |
| Windows integration | `windows` crate (windows-rs): `WH_KEYBOARD_LL`/`WH_MOUSE_LL`, `SendInput`, `Shell_NotifyIconW` | Same behaviour as today. A TSF text service (real predictit) is future work |
| Settings storage | `serde` + `serde_json`; atomic write (temp file + rename) | – |
| Settings UI | `eframe`/`egui`: one window for Linux and Windows, optional cargo feature `ui` | Alternatives: `gtk4-rs` on Linux + a native Win32 dialog |
| Async runtime | None in our code; `zbus` blocking API (`zbus::blocking`) | Avoids pulling in `tokio` |
| Privacy enforcement | Crate boundaries + `cargo-deny` bans + `clippy.toml` disallowed APIs + `xtask audit` + `strace` CI test | Replaces the Python AST and runtime audits |
| Python code | Keep it in the repo as a **reference** until Rust passes the shared test cases, then remove it | Lets the Rust output be checked against known-good behaviour |

---

## 1. Ground rules (apply to every phase)

| Rule | Enforced by |
| --- | --- |
| `vietime-core` has no dependencies, no `unsafe`, and no `std::fs`/`std::net`/`std::process`/`std::env` use | `xtask audit` (cargo metadata + source scan) + `clippy.toml` |
| Only `vietime-ibus` may depend on `zbus`; its only socket is the IBus/session D-Bus unix socket | `cargo-deny` + `xtask audit` |
| Only `vietime-windows` may depend on `windows` or use `unsafe`, and only in its `sys` module | `xtask audit` (each other crate has `#![forbid(unsafe_code)]`) |
| No network clients/servers, logging/telemetry, clipboard or input-capture crates | `deny.toml` `[bans]` |
| No `std::process::Command`; the Windows "Settings…" menu entry uses `ShellExecuteW` | `clippy.toml` `disallowed-methods` |
| The only file ever written is `settings.json` (one reviewed `#![allow]` in `vietime-config::save`) | `clippy.toml` disallows `fs::write`, `File::create`, `OpenOptions::new` |
| Output is always NFC | Core tests + fuzz target |
| Installers write only under `$HOME`; the user profile, never `sudo`/admin; uninstallers remove only marker-tagged files | Script review + manual check |
| Typing behaviour changes update `docs/typing-rules.md` in the same change | Code review |
| `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo deny check`, `cargo xtask audit` pass | CI |

---

## 2. Workspace layout

```text
VietIME/
├── Cargo.toml              [workspace] members, shared [workspace.dependencies], release profile
├── rust-toolchain.toml     clippy.toml  deny.toml  rustfmt.toml  .gitignore  (target/)
├── crates/
│   ├── vietime-core/       NO deps. Engine + Unicode + syllable + English data
│   │   ├── src/lib.rs      pub use; convert()
│   │   ├── src/chars.rs     compose(base, mark, tone, upper) -> char  (precomposed table)
│   │   ├── src/method.rs    Method (Telex, VNI), Kind, Action, interpret()
│   │   ├── src/composer.rs  Composer, Letter, Output, tone placement, undo, restore
│   │   ├── src/syllable.rs  initials/finals/nuclei tables, is_valid_syllable()
│   │   ├── src/english.rs   include_str!(word list), contains(), looks_vietnamese(), DEFAULT_ENGLISH_FIRST
│   │   └── data/english_words.txt
│   │   ├── tests/{telex,vni,composition,restore,golden}.rs   tests/data/golden.tsv
│   │   └── fuzz/            cargo-fuzz target "composer"
│   ├── vietime-config/     serde, serde_json. Settings, paths, load/save
│   ├── vietime-ibus/       Controller (pure, all OS) + dbus module (cfg linux, zbus)
│   ├── vietime-windows/    DirectTyper (pure, all OS) + sys module (cfg windows, windows crate)
│   ├── vietime-ui/         eframe settings window (optional)
│   └── vietime/            binaries: `vietime` (CLI, all OS), `vietimew` (Windows GUI subsystem)
├── xtask/                  cargo xtask: audit | build-english-words | export-golden | dist
├── data/vietime.xml.in     IBus component template (@EXEC@ @VERSION@ @SETUP@)
├── scripts/                install-user.sh uninstall-user.sh install-user.ps1 uninstall-user.ps1
└── docs/
```

Crate dependency graph (enforced by `xtask audit`):

```text
vietime-core ←─ vietime-config ←─ vietime-ibus ←─┐
     ▲              ▲        ←─ vietime-windows ←┼─ vietime (bin)
     └──────────────┴──────────vietime-ui ←──────┘
```

---

## 3. Phase plan

```text
P0 Env + IBus spike ─┐
P1 Workspace/CI ─────┼──▶ P2 chars ─▶ P3 Composer ─▶ P4 Auto-restore ──┬─▶ P6 IBus front end ─▶ P8 Linux install
                     │                                                 ├─▶ P7 Windows front end ─▶ P9 Windows install
                     └─▶ P5 Config + privacy tooling (parallel to P3)──┴─▶ P10 CLI + settings UI ─▶ P11 Release
```

| Phase | Deliverable | Exit criterion |
| --- | --- | --- |
| P0 | `docs/environment-report.md`, throwaway `zbus` spike | A Rust process registers with IBus and receives `ProcessKeyEvent` |
| P1 | Workspace, toolchain, lints, deny, xtask stub, CI | `cargo test` / `clippy` / `deny` are green on Linux and Windows |
| P2 | `chars.rs` | Every base × mark × tone gives one NFC code point |
| P3 | `method.rs`, `composer.rs` (restore off) | Telex/VNI tables pass with `auto_restore = false` |
| P4 | `syllable.rs`, `english.rs`, restore layers, golden test, fuzz | Restore tables + `golden.tsv` (from the Python reference) pass; fuzzing runs 10 min without findings |
| P5 | `vietime-config`, `xtask audit`, `clippy.toml`, `deny.toml` | Audits pass; corrupt settings fall back to defaults |
| P6 | `vietime-ibus` | Controller tests pass; engine works in GNOME Text Editor |
| P7 | `vietime-windows` | DirectTyper tests pass; manual smoke test in Notepad |
| P8 | Linux installer/uninstaller | VietIME is listed in GNOME Input Sources without `sudo` |
| P9 | Windows installer/uninstaller | Start-menu and startup shortcuts work without admin |
| P10 | CLI + `vietime-ui` | Settings persist; the "Try it" preview equals `convert()` |
| P11 | Manual app matrix, security review, docs, remove Python | §14 checklist is green |

---

## 4. Phase 0 – Environment and IBus protocol spike

1. Record the Rust toolchain version, `ibus version`, `$XDG_SESSION_TYPE`, and whether
   `org.freedesktop.IBus.session.GNOME.service` is running.
2. **IBus address.** Read `IBUS_ADDRESS`, otherwise parse
   `~/.config/ibus/bus/machine-id` → `unix:display=`. Confirm how the display part is
   named under X11 (`DISPLAY=:0`) and under Wayland on this machine.
3. **Protocol.** Copy the D-Bus introspection XML for `org.freedesktop.IBus.Factory`,
   `org.freedesktop.IBus.Engine` and `org.freedesktop.IBus.Service` from the Ibus 1.5.29 sources
   (`src/ibusengine.c`, `src/ibusfactory.c`, `src/ibusservice.c`) into `docs/ibus-protocol.md`, along with the
   `IBusText` / `IBusAttrList` / `IBusAttribute` serialization (see §9.3). Do not guess method names or
   signatures.
4. Spike a `zbus` program that claims `org.freedesktop.IBus.VietIME`, serves `CreateEngine`, logs nothing,
   and commits a fixed string on any key. Run it against a private `ibus-daemon` (separate `HOME` and D-Bus).
5. Component discovery (already known from the Python work, re-verify): IBus 1.5.29 scans only
   `/usr/share/ibus/component`. A user component needs `IBUS_COMPONENT_PATH` set for the daemon **and**
   `ibus write-cache`.
6. Windows: MSVC toolchain (`x86_64-pc-windows-msvc`) and the Windows SDK are available.

---

## 5. Phase 1 – Workspace, lints and CI

- Workspace `Cargo.toml`: `resolver = "2"`, shared `[workspace.package]` (version 0.1.0, MIT, edition,
  rust-version) and `[workspace.lints]` (`unsafe_code = "forbid"` by default; `vietime-windows` overrides
  this to `deny` and allows it locally in `sys`). Release profile: `lto = "thin"`, `codegen-units = 1`,
  `strip = true`. Keep the default `panic = "unwind"`: the Windows hook relies on `catch_unwind`.
- `clippy.toml`:
  - `disallowed-methods`: `std::process::Command::new`, `std::net::TcpStream::connect`,
    `std::net::TcpListener::bind`, `std::net::UdpSocket::bind`, `std::fs::write`, `std::fs::File::create`,
    `std::fs::OpenOptions::new`, `std::env::set_var`.
  - `disallowed-macros`: `std::dbg`.
- `deny.toml`: licenses allow-list (MIT, Apache-2.0, BSD, Unicode-3.0, Zlib). `[bans]` deny `request hyper`,
  `curl tokio isahc surf log tracing env_logger sentry arbitrary clipboard rdev enigo`
  `device_query inputbot`. If `zbus` or `eframe` pulls in a banned crate transitively, review it and wrap
  it with an explicit allowance that has a comment.
- `xtask` stub with sub-commands (see §8.3).
- CI (GitLab, matching the monorepo): runs on `ubuntu-24.04` and `windows`: fmt, clippy, test, deny, xtask
  audit. A nightly job runs fuzzing for 10 minutes.

---

## 6. Phase 2 – Characters (`vietime-core::chars`)

```rust
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mark { #[default] None, Circumflex, Breve, Horn, Stroke }   // Stroke only on 'd'
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tone { #[default] None, Sac, Huyen, Hoi, Nga, Nang }
pub const VOWELS: &[char] = &['a','e','i','o','u','y'];
pub fn valid_mark(base: char, mark: Mark) -> bool;                   // a:^ e:^ o:^ u:+ u:d: i:-
pub fn compose(base: char, mark: Mark, tone: Tone, upper: bool) -> char;
```

- Implement `compose` with a static table of the 12 marked vowels (`a à ả ã â ă e è é ê i ì í ì o ò ó ô ơ u ù ú ư`) × 6 tones,
  plus `d` + `Stroke`. Uppercase with `char::to_uppercase` (every entry maps to exactly one char; a test checks this).
- Tests: every combination equals the NFC form of base + combining marks (checked with the
  `unicode-normalization` dev-dependency); invalid combinations are rejected (`debug_assert` + a
  `valid_mark` test).

---

## 7. Phase 3 – Engine core (`vietime-core`)

### 7.1 Method and actions (`method.rs`)

```rust
pub enum Method { Telex, Vni }
pub enum Kind { Tone(Tone), Circumflex { base: Option<char> }, Horn, Breve, HornOrBreve, Stroke, Clear }
pub struct Action { pub kind: Kind }
impl Method {
    pub fn interpret(self, ch: char) -> Option<Action>;  // case-insensitive
    pub fn is_word_char(self, ch: char) -> bool;        // ASCII letters
    pub fn stroke_may_target_initial(self) -> bool;    // Vni: true
    pub fn parse(s: &str) -> Option<Self>;              // "telex" | "vni"
}
```

- Telex: `s f r x j` -> tone 1-5; `a e o` -> `Circumflex(base)`; `w` -> `HornOrBreve`; `d` -> `Stroke`;
  `z` -> `Clear`.
- VNI: `1`-`5` tone, `6` circumflex (any of a, e, o), `7` horn, `8` breve, `9` stroke, `0` clear.

### 7.2 Composer (`composer.rs`)

```rust
pub struct Options { pub modern_tone: bool, pub auto_restore: bool, pub english_words: HashSet<String> }
#[derive(Debug, PartialEq, Eq, Default)]
pub struct Output { pub handled: bool, pub commit: String, pub preedit: String }
struct Letter { ch: char, upper: bool, mark: Mark, from_w: bool }
pub struct Composer {
    method: Method, pub opts: Options,
    letters: Vec<Letter>, tone: Tone, raw: String,
    escaped: Vec<char>,     // keys undone by repetition (few, so a Vec is enough)
    edited: bool,           // Backspace was used
    english: bool,          // live-detected English: the rest of the word is literal
}
impl Composer {
    pub fn new(method: Method, opts: Options) -> Self;
    pub fn set_method(&mut self, m: Method);   // also resets state
    pub fn feed(&mut self, ch: char) -> Output;
    pub fn backspace(&mut self) -> Output;
    pub fn escape(&mut self) -> Output;
    pub fn flush(&mut self) -> String;
    pub fn reset(&mut self);
    pub fn preedit(&self) -> String;
    pub fn is_composing(&self) -> bool;
}
pub fn convert(text: &str, method: Method, opts: &Options) -> String;
```

`convert` feeds each char; on `!handled` it appends `commit` and the char itself; it flushes at the end.
It is used by the tests, the CLI, the settings preview and the golden test.

Build it in this order, adding the matching test table at each step. Use a small
`cases!(method, restore, [("tieengs","tiêng"), ...])` macro or `rstest`.

1. **Literal word building.** A non-word char returns `Output { handled: false, commit: flush() }`.
2. **Vowel groups** (`vowel_flags`, `cluster() -> Option<Range<usize>>`): `u` after `q` is a consonant;
   in `gi` + vowel the `i` is a consonant; `gi` alone keeps `i` (`gì`).
3. **Tone placement** (`tone_index`):
   1. the last vowel with a mark (`ươ` -> `ó`);
   2. a single vowel;
   3. two unmarked vowels: the 2nd if a final follows (`toán`), otherwise the 1st (`ái`, `múa`), except
      `oa oe uy` which use the 2nd when `modern_tone` is on;
   4. three vowels: the middle one (`loài`, `khuỷu`).
4. **Tone action.** With no vowel it is a literal. A stop final (`c ch p t`) with a tone other than
   sắc/nặng gives a literal. The same tone again undoes it; a different tone replaces it.
5. **Circumflex.** The last matching vowel; with Telex it may come after final consonants (`toana` -> `toàn`).
   The same mark again undoes it.
6. **Horn / breve / Telex `w`:**
   - `aw` -> `ă`; `ow`/`uw` -> `ơ`/`ư`;
   - `uo` + `w` with no final -> `uơ`, which becomes `ươ` once a final is added (`thuow` + `ng` -> `thuông`).
   - With the final already present `uo`+`w` -> `uơ` (`duongw`).
   - `ua` + `w` at word end -> `ua`.
   - A lone `w` -> `ư` (`from_w`); `ww` -> `w`.
7. **Stroke.** Telex: adjacent `dd` only. VNI `9`: the `d` just typed or the initial `d`.
8. **Clear** (`z`/`0`): the tone first, then the marks; with nothing to clear it is a literal.
9. **Undo by repetition.** Push the key onto `escaped` and append it literally; every later modifier in the
   word is literal (`asss` -> `ass`, `therre` -> `there`, `a66` -> `a6`).
10. **VNI digits** with no target are plain digits and end the word (`2024`, `ba7`).
11. **Case.** The case of the affected letter is kept (`ĐDAJI` -> `ĐẠI`, `đD` -> `đ`).
12. **Backspace** removes the last displayed letter and its mark. Drop the tone if it was on that letter
    or if no vowel group remains. Set `edited = true` and rebuild `raw` from the remaining base letters.
    With no word in progress -> not handled.
13. **Escape** commits `raw` and resets (handled). With no word in progress -> not handled.
14. **Render** with `chars::compose` and the tone at `tone_index`.

Tests to port from the Python tables: `tieengs`->tiêng, `nguowif`->người, `dduowcj`->được,
`Vieetj`->Việt, `quas`->quá, `gias`->giá, `gif`->gì, `hoaf`->hoà/hòa, `khuyur`->khuỷu, `toana`->toàn, `thuow`,
`thuowng`, `w`, `tw`, the undo, `z` and uppercase cases. VNI: `tie6ng1`, `ngu7o7i2`, `d9u7o7c5`, `2024`,
`ba7`, `a66`, `0`.

---

## 8. Phase 4 – Auto-restore, golden tests, fuzzing

### 8.1 `syllable.rs`

Tables as `&'static [&str]`: `INITIALS`, `FINALS` (`"" c ch m n ng nh p t`), `STOP_FINALS`, prefix sets
for partial input (computed once with `LazyLock`), `NUCLEI`, `NEEDS_FINAL` (`ă â ã iê yê uô uâ uyê ươ`),
`NO_FINAL` (semivowel-ending nuclei plus `ia ua ua uya`).
`pub fn is_valid_syllable(initial: &str, nucleus: &str, final_: &str, tone: Tone) -> bool` is deliberately
permissive: a false "invalid" breaks real Vietnamese.

### 8.2 `english.rs`

- `static WORDS: LazyLock<HashSet<&'static str>>` built from `include_str!("../data/english_words.txt")`,
  skipping `#` lines. The list is compiled in, so nothing is read at runtime.
- `MIN_LENGTH = 4`. `looks_vietnamese(w)`: one tone key and it is the last key (`bans`, `cats`), except
  this word goes in `contains(w)`: length ≥ 4, in the list, and not `looks_vietnamese`.
- `DEFAULT_ENGLISH_FIRST = ["arm","as","ex","her","his","if","is","of","on","or","per","us","war","was"]`.
- `cargo xtask build-english-words [/usr/share/dict/american-english]` regenerates the list. It keeps
  4-letter words for which `convert(w, Telex, restore_on, without the list) != w` and
  `!looks_vietnamese(w)`. The core needs the test-only hook to disable the list, for example
  `english::contains_with(&EMPTY)`. Never edit the generated file by hand.

### 8.3 Restore layers in `Composer` (Telex with `auto_restore` only)

1. **Live** (`cannot_be_vietnamese`, after each key unless `edited` or `escaped` is set). The word cannot
   be Vietnamese when it has:
   - an onset that is not an initial prefix (`cl`, `str`, `f…`, `j…`);
   - `w` followed by one of `b d g h k l q r v z`;
   - a second vowel group;
   - a final that is not a tone prefix;
   - a stop final with a tone other than sắc/nặng.

   Then `go_english()` replaces the letters with the raw keys and sets `english = true`.
2. **End of word** (`should_restore` in `flush`). Never after Backspace. Only if something was
   transformed (`raw != plain`). Restore if `english::contains(raw)` or `raw` is in `opts.english_words`
   (this also overrides an undo). Otherwise keep the undo if `escaped` is non-empty. Otherwise restore
   when the word is not a valid syllable.
3. **Vietnamese wins** for words of ≤ 3 letters and for a single trailing tone key, unless the word is
   on the "Always English" list.
4. **Predicit** shows the raw keys while a word on the bundled list is being typed.

Restore tests: `class string window HTTP Google API banana` stay literal; `text next there test pass
affect` restore; `win wow` restore; `bans`->bàn, `cats`->cát, `car`->cà, `its`->ít, `is`->ís;
`text`->têxt; no restore after Backspace; never with VNI; restore off gives `text`->têt.

### 8.4 Golden tests against the Python reference

- `cargo xtask export-golden` runs the existing Python engine (`PYTHONPATH=src python -m vietime convert`
  or a small helper script) over every Python test-table case plus a generated corpus. The corpus is the
  `american` words plus Vietnamese syllables generated from initials × nuclei × finals × tone keys in
  both methods. The result is written to `crates/vietime-core/tests/data/golden.tsv` as
  `method \t modern \t restore \t input \t expected`.
- `tests/golden.rs` asserts that `convert` matches every row and reports the first 50 mismatches.
- The TSV is committed, so the Python code can be deleted in P11 and the tests still run.

### 8.5 Fuzzing (`cargo-fuzz`, target `composer`)

Feed an arbitrary sequence of keys, Backspace, Escape and flush. Invariants:

- no panic;
- output is NFC;
- `escape()` commits exactly `raw` when no Backspace happened;
- `preedit` is empty iff `is_composing()`.

---

## 9. Phase 5 – Config and privacy tooling

### 9.1 `vietime-config`

- Path: `$XDG_CONFIG_HOME/vietime/settings.json`, falling back to `%APPDATA%\vietime` on Windows, then
  `~/.config/vietime`. Read env vars with `std::env::var_os`; no `dirs` crate.
- `#[derive(Serialize, Deserialize)] struct Settings { method, enabled, modern_tone, auto_restore,
  english_words: Vec<String> }`.
- Deserialize through `serde_json::Value` and validate each field separately; an invalid field falls back
  to its default.
- `english_words` is normalized: lowercase `[a-z]{1,32}`, sorted, de-duplicated.
- `load()`: a missing or corrupt file returns the defaults.
- `save()`: write a temp file in the same directory, flush with `sync_all`, then `rename`. This is the
  only allowed file write.
- `impl From<&Settings> for vietime_core::Options`.
- Tests: round-trip; corrupt file; mixed valid and invalid fields; the file contains exactly the 5 keys.

### 9.2 Static enforcement

`clippy.toml` and `deny.toml` from P1, plus `#![forbid(unsafe_code)]` in every crate except
`vietime-windows`.

### 9.3 `cargo xtask audit` (runs in CI)

1. `cargo metadata`: `vietime-core` has no non-dev dependencies. `zbus` is reachable only from
   `vietime-ibus`; `windows`/`windows-sys` only from `vietime-windows` (and `eframe` on Windows, which is
   reviewed). `vietime-ibus` and `vietime-windows` do not depend on each other.
2. Source scan: `unsafe` appears only under `crates/vietime-windows/src/sys/`. No `std::net`,
   `std::process` or `std::fs` in `vietime-core`. No `println!`/`eprintln!` in the front-end crates while
   handling keys; the CLI binary is allowed to print.
3. The binary contains no `english_words.txt` reads at runtime (`include_str!` only).

### 9.4 Runtime check (Linux CI)

`strace -f -e trace=network,open,execve` on `vietime convert` with a long Telex/VNI input. Assert:
no socket calls, no `execve` after start-up, no `openat` with `O_WRONLY|O_RDWR|O_CREAT`. A second job
runs the IBus engine against a private daemon and asserts that the only socket is the IBus unix socket.

---

## 10. Phase 6 – IBus front end (`vietime-ibus`)

### 10.1 `controller.rs` (pure, compiled and tested on every OS)

```rust
pub trait Sink { fn commit(&mut self, text: &str); fn show_preedit(&mut self, text: &str); fn hide_preedit(&mut self); }
pub struct Controller<S: Sink, L: Fn()> { ... }
impl Controller {
    pub fn process_key(&mut self, keyval: u32, keycode: u32, state: u32) -> bool;
    pub fn focus_in(&mut self); pub fn focus_out(&mut self); pub fn reset(&mut self);
    pub fn set_content_type(&mut self, purpose: u32, hints: u32); pub fn set_screen_locked(&mut self, locked: bool);
}
```

Contract, the same as today:

- A key release, disabled engine, secret field, locked screen, bare modifier keysym (`0xFF01…0xFFFE`) or
  `ISO_Level3_Shift` -> `false`.
- Ctrl, Alt (MOD1), Super, Hyper or Meta held -> commit the word, `false`.
- Backspace (`0xFF08`) and Escape (`0xFF1B`) are handled only while composing.
- Printable ASCII and keypad digits are `feed`. A boundary key with a pending word commits `word + key` in
  **one** commit, so the order is preserved.
- Other keys (Enter, Tab, arrows) -> commit the word, `false`.
- `focus_in` re-reads settings. `focus_out` drops state. Password/PIN purposes (8/9) or the PRIVATE hint
  (`(1 << 11)`) set secret mode.

Tests use a recording `Sink`; port all cases from `test_ibus_adapter.py`.

### 10.2 `dbus.rs` (`#[cfg(target_os = "linux")]`, `zbus::blocking`)

- Connect to the IBus bus address found in P0 and request the name `org.freedesktop.IBus.VietIME`.
- `/org/freedesktop/IBus/Factory` implements `org.freedesktop.IBus.Factory.CreateEngine(s) -> o`. Each call
  creates `/org/freedesktop/IBus/Engine/<n>` with its own `Controller`.
- The engine object implements `org.freedesktop.IBus.Engine` exactly as recorded in
  `docs/ibus-protocol.md`:
  - `ProcessKeyEvent(uuu) -> b`, `FocusIn`, `FocusOut`, `Reset`, `Enable`, `Disable`, content-type updates,
    `SetCapabilities`, `SetCursorLocation`, `SetSurroundingText`; the other methods are no-ops;
  - `org.freedesktop.IBus.Service.Destroy` removes the object;
  - signals `CommitText(v)` and `UpdatePrededitText(v u b u)` with mode `IBUS_ENGINE_PREDICT_COMMIT (1)`,
    plus `HidePreeditText`.
- `IBusText` encoding (variant structures inside a `v{}`):
  `{"IBusText", a{sv}, s, v:["IBusAttrList", a{sv}, av:[["IBusAttribute", a{sv}, u type=1 underline,
  u value=1 single, u start, u end]})]}`.
  Round-trip tests check the encoding against byte fixtures captured from a real IBus in P0.
- Lock screen: subscribe to `org.gnome.ScreenSaver.ActiveChanged` on the **session** bus and call
  `GetActive` once at start-up.
- `vietime --ibus` runs this loop. Exit cleanly when the bus disconnects.

### 10.3 Component template (`data/vietime.xml.in`)

Same content as the current `component.xml`: name `org.freedesktop.IBus.VietIME`, engine `vietime`,
language `vi`, layout `us`, symbol `VIME`, rank 80, `<exec>@EXEC@</exec>` = `~/.local/bin/vietime --ibus`,
`<setup>@SETUP@</setup>` = `~/.local/bin/vietime settings`.

---

## 11. Phase 7 – Windows front end (`vietime-windows`)

### 11.1 `typer.rs` – `DirectTyper` (pure, tested on every OS)

There is no preedit on Windows, so the word is written into the application and rewritten in place.

```rust
pub trait Injector { fn edit(&mut self, erase: usize, text: &str); fn replay_key(&mut self); }
impl DirectTyper {
    pub fn process_char(&mut self, ch: char) -> bool;    // true = swallow the key
    pub fn process_backspace(&mut self) -> bool;
    pub fn process_escape(&mut self) -> bool;
    pub fn process_other(&mut self) -> bool;
    pub fn focus_changed(&mut self); pub fn set_secret(&mut self, b: bool); pub fn toggle_paused(&mut self) -> bool;
}
```

- `shown: String` holds the word currently on screen.
- `process_char`: a plain append (`preedit == shown + ch`) lets the key through. Otherwise swallow the key
  and rewrite with the minimal common-prefix diff, counting `erase` in **chars** (UTF-16 is a non-issue
  because every Vietnamese char is one BMP code unit).
- `process_backspace`: let it through when the result equals `shown` minus its last char; otherwise rewrite.
- `process_escape`: rewrite to the raw keys and consume the key.
- `finish(text)`: if the final text differs from `shown`, rewrite and then call `replay_key()`.

Port all cases from `test_windows_typer.py`, using a recording injector.

### 11.2 `sys/` (`#[cfg(windows)]`, the only `unsafe` code)

- Hook state lives in a `thread_local!` `RefCell` on the message-loop thread. Keep the hook callbacks
  short; never panic across FFI (`catch_unwind` and fall back to `CallNextHookEx`).
- `WH_KEYBOARD_LL`:
  - skip events with `dwExtraInfo == 0x5649_454D` ("VIEM"), bare modifiers and `VK_PACKET`;
  - translate with `ToUnicodeEx` using the foreground thread's keyboard layout;
  - Ctrl/Alt/Win combos reset the word and pass the key through;
  - Ctrl+Left Shift and Ctrl+Alt+Z toggle pause.
- `WH_MOUSE_LL`: a button press resets the word.
- Focus tracking with `GetGUIThreadInfo` on every key. On a focus change, call `focus_changed()` and
  detect password fields (`ES_PASSWORD` on classic edit controls).
- Injection: `SendInput` with `KEYEVENTF_UNICODE` for text and `VK_BACK` for erasing, every event tagged.
- Tray icon: `Shell_NotifyIconW` with the icon drawn into a 32-bpp DIB (`"V"` when on, grey `"E"` when off).
  Left click toggles. The menu has On/Off, Telex/VNI, Settings… (`ShellExecuteW` -> `vietime.exe settings`)
  and Quit.
- Single instance: mutex `Local\VietIME.Singleton`. `stop` finds the tray window class `VietIMETray` and
  posts `WM_CLOSE` to it.
- Per-monitor DPI awareness v2.

### 11.3 Binaries

- `vietime.exe` (console subsystem): the CLI.
- `vietime.exe` (`#[windows_subsystem = "windows"]`): `start` (the service) and `settings`. It shares
  `main` logic with the CLI through a library module.
- `vietime start` launches `vietime.exe start` with `ShellExecuteW`, so no console window is left open.
- **Never** test the hook by injecting keys from an automated shell; the hook is global.

---

## 12. Phases 8–9 – User-space installers

A single Rust binary needs no interpreter. That removes the Python/`gi` checks of the old installer.

**Linux** (`scripts/install-user.sh [--restart-ibus] [--from target/release]`, `uninstall-user.sh [--purge]`):

1. Copy `vietime` to `~/.local/bin/vietime`. Record the marker in
   `~/.local/share/vietime/installed-files` (`#VietIME-owned`).
2. Render `data/vietime.xml.in` to `~/.local/share/ibus/component/vietime.xml`.
3. Write `~/.config/environment.d/60-vietime-ibus.conf` containing
   `IBUS_COMPONENT_PATH=/usr/share/ibus/component:$HOME/.local/share/ibus/component`, and run
   `systemctl --user set-environment` for the current session.
4. Rebuild the cache with `IBUS_COMPONENT_PATH=… ibus write-cache`. With `--restart-ibus`, run
   `systemctl --user restart org.freedesktop.IBus.session.GNOME.service`.
5. Add `~/.local/share/applications/vietime-settings.desktop`.
6. Uninstall removes only the recorded/marked files. `--purge` also removes `~/.config/vietime`.

**Windows** (`install-user.ps1 [-Start] [-NoAutostart] [-AddToPath]`, `uninstall-user.ps1 [-Purge]`):

1. Copy `vietime.exe` and `vietimew.exe` to `%LOCALAPPDATA%\VietIME\bin` and write the marker file.
2. Create Start-menu shortcuts `VietIME.lnk` (-> `vietime.exe start`) and `VietIME Settings.lnk`, plus
   `Startup\VietIME.lnk` unless `-NoAutostart`. Add `bin` to the user `PATH` only with `-AddToPath`.
3. Uninstall runs `vietime stop`, then removes the marked files and shortcuts and the `PATH` entry.
   `-Purge` also removes `%APPDATA%\VietIME`.

`cargo xtask dist` builds release archives: `vietime-<ver>-linux-x86_64.tar.gz` and
`vietime-<ver>-windows-x86_64.zip`, each with the binaries, scripts, component template and README.

---

## 13. Phase 10 – CLI and settings UI

### CLI (`clap` with derive; `vietime` crate)

| Command | Behaviour |
| --- | --- |
| `--ibus` | Run the IBus engine (Linux) |
| `config [--method telex|vni] [--enable] [--disable] [--auto-restore|--no-auto-restore] [--tone-style modern|classic]` | With no flags, show the settings; otherwise update and save them |
| `convert [--method M] TEXT` | Print `convert()` using the saved settings, or the flags |
| `check` | Linux: is the IBus address reachable and is the component installed. Windows: can hooks be set |
| `settings` | Open the settings window (needs feature `ui`) |
| `start` / `stop` | Windows only |
| `--version` | Print the version |

### Settings UI (`vietime-ui`, eframe)

- Controls: an on/off toggle, Telex/VNI, tone style, auto-restore, the *Always English* list
  (Add / Remove / Reset to default; invalid entries are reported) and a "Try it" box that shows
  `convert(input, settings)` live.
- Every change calls `vietime_config::save`.
- Pure helpers (`parse_words`, `preview`) are unit-tested.

---

## 14. Phase 11 – Release checklist

- [ ] fmt, clippy (`-D warnings`), test, deny and `xtask audit` are green on Linux and Windows. Golden
      test is 100 %. Nightly fuzzing has no open findings.
- [ ] The `strace` runtime check passes (no sockets apart from the IBus/D-Bus unix socket, no writes,
      no `exec`).
- [ ] Linux manual matrix: GNOME Text Editor, Firefox, VS Code, LibreOffice, Terminal, under X11 and
      Wayland; password fields and the lock screen are bypassed.
- [ ] Windows manual matrix: Notepad, Edge/Chrome, VS Code, Word, Windows Terminal; tray and hotkeys
      work. The elevated-window limitation is documented.
- [ ] Install, uninstall and reinstall work without `sudo`/admin and touch only the documented paths.
- [ ] Python implementation removed (`src/`, `tests/`, `pyproject.toml`); `golden.tsv` kept.
- [ ] Docs rewritten for Rust: README (build with `cargo build --release`, quick start, cheat sheet,
      troubleshooting), `architecture.md` (crates and graph), `security.md` (new enforcement mechanisms),
      `environment-report.md`, `ibus-protocol.md`, `AGENTS.md` (cargo commands, rules from §1).
- [ ] `typing-rules.md` is updated only to replace Python names (`Composer::cannot_be_vietnamese` ->
      `Composer::cannot_be_vietnamese`, `scripts/build-english-words.py` -> `cargo xtask
      build-english-words`).

---

## 15. Risks and mitigations

| Risk | Mitigation |
| --- | --- |
| The IBus D-Bus protocol is under-documented; mistakes in `IBusText` encoding fail silently | P0 spike + protocol notes copied from the IBus sources + byte-fixture tests; fallback: FFI to `libibus` |
| The IBus address differs under Wayland or a non-GNOME session | Read `IBUS_ADDRESS` first, then the address file (verified in P0); `vietime check` reports which source was used |
| The Rust engine drifts from the specified behaviour | Golden TSV from the Python reference + ported test tables + `typing-rules.md` as the spec |
| The user IBus component is not discovered | `IBUS_COMPONENT_PATH` via `environment.d` + `ibus write-cache` + a service restart |
| Banned crates pulled in transitively (`zbus`, `eframe`) | `cargo deny`; review each exception, disable default features |
| A panic inside a Windows hook callback | `catch_unwind` + pass the key through (needs `panic = "unwind"`); keep the hook path panic-free and covered by `DirectTyper` tests and fuzzing |
| Windows rewrite/replay ordering bugs | All ordering logic in `DirectTyper`, unit-tested with a fake injector |
| Concerns about the global hook (Windows) | `unsafe`/Win32 confined to `sys/`; nothing persisted; password fields and pause skip processing; documented in `security.md` |
| Apps handle preedit or injected Backspace differently | Manual app matrix; known limitations documented |
