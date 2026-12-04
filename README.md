# Vime

Bộ gõ tiếng Việt mã nguồn mở cho **Linux** và **Windows**, viết bằng Rust với giao diện **Slint**.

Vime dùng kiểu gõ **Telex**, đặt dấu theo cả kiểu cũ và kiểu mới, tự động khôi phục từ tiếng Anh, hỗ trợ gõ tắt và chèn ký tự Unicode an toàn.

> Trạng thái: giai đoạn 1–4 và 6 đã có mã nguồn chạy được. Backend nhập liệu Linux (IBus/Fcitx5 — giai đoạn 5) được tạm hoãn; giao diện vẫn chạy trên Linux để cấu hình và thử nghiệm engine.

## Tính năng

- **Telex**: `vieejt → việt`, `tieengs → tiếng`, `dduwowcj → được`, `w → ư`, `dd → đ`, `aw → ă`, `ow → ơ`.
- **Đặt dấu**:
  - Kiểu mới: `hoà`, `thuý`, `hoà` khi vần mở.
  - Kiểu cũ: `hòa`, `thúy`.
  - Vần có phụ âm cuối luôn đặt dấu đúng: `hoàn`, `chuẩn`, `người`.
- **Quy tắc chính tả**: `c/k/q`, `g/gh`, `ng/ngh`, âm cuối `ch/nh/ng`, âm cuối tắc `p/t/c/ch` chỉ nhận sắc hoặc nặng.
- **Gõ đôi để hoàn tác**: `aaa → aa`, `ass → as`, `dod → đo`, `dodd → dod`.
- **Giữ nguyên `off`/`offline`**: hai chữ `f` không bị gộp.
- **Tự động khôi phục tiếng Anh** ở cuối từ: `text`, `expect`, `water`, `window`, `their`, `pair`, `raw`, `fix`, `risk`, `looks`, `things`, `offline`, `user`, `metric`…
- **Ưu tiên có thể chỉnh**: mặc định gõ đôi sửa dấu thắng khôi phục (`hiss → his`); bật `restore_priority` trong GUI/TOML để giữ từ gốc tiếng Anh (`hiss` giữ nguyên `hiss`).
- **Không khôi phục nhầm** các từ Việt có chủ đích: `bán`, `thí`, `bê`, `đắk`, `lắk`, `búk`, `việt`.
- **Backspace chính xác**: engine ghi nhớ phím gốc và phát lại cả từ, nên dấu và chữ được tính lại đúng.
- **Gõ tắt / macro**: `vn → Việt Nam`, `hcm → Hồ Chí Minh`, `ko → không`, `dc → được`, `ng → người`, `sđt → số điện thoại`; hỗ trợ khớp chữ hoa/thường.
- **Windows**: hook bàn phím toàn cục `WH_KEYBOARD_LL`, chèn Unicode bằng `SendInput` (`KEYEVENTF_UNICODE`), phím tắt `Alt+Z`, tray icon VI/EN.
- **Slint GUI**: cửa sổ cấu hình 3 tab (Chung / Gõ tắt / Hệ thống), lưu TOML, mở thư mục cấu hình.

## Cấu trúc workspace

```
crates/
  vime-core/      engine Telex thuần Rust, không phụ thuộc nền tảng
  vime-config/    đọc/ghi cấu hình TOML
  vime-windows/   hook bàn phím + SendInput + IPC giữa hai tiến trình (chỉ Windows)
  vime-linux/     backend IBus/Fcitx5 (giai đoạn 5 — khung chờ, chưa triển khai)
  vime-gui/       giao diện Slint + daemon nền (tray) trên Windows
```

### Engine

`vime-core` nhận từng phím và trả về một `Step`:

```rust
pub struct Step {
    pub consumed: bool,   // phím có bị nuốt không
    pub backspace: usize, // số ký tự cần xoá trước con trỏ
    pub text: String,     // ký tự cần chèn
    pub boundary: bool,
}
```

Backend chỉ cần áp dụng `backspace` rồi chèn `text`. Nhờ vậy engine không phụ thuộc vào API đồ hoạ hay clipboard.

Các module chính:

| Module | Vai trò |
| --- | --- |
| `buffer.rs` | biểu diễn ký tự (`base`, dấu, hoa/thường) và bảng Unicode |
| `syllable.rs` | tách âm đầu / vần / âm cuối, xử lý `qu`, `gi` |
| `validation.rs` | kiểm tra chính tả và phonotactics |
| `vowel_matrix.rs` | 43 vần hợp lệ, vị trí đặt dấu |
| `engine.rs` | pipeline Telex, hoàn tác, backspace, macro |
| `restore.rs` | quy tắc khôi phục tiếng Anh |
| `shortcut.rs` | gõ tắt |
| `dictionary.rs` | từ điển Anh/Việt nhúng sẵn |

## Cài đặt và chạy

Yêu cầu: Rust 1.88 trở lên (workspace dùng edition 2021; Slint 1.19 dùng fontique yêu cầu Rust ≥ 1.88).

```bash
git clone <repo-url> vime
cd vime
cargo test --workspace
cargo run -p vime-gui
```

### Linux

Giao diện cần thư viện đồ hoạ thông thường:

- X11 hoặc Wayland, `libfontconfig.so.1`, `libxkbcommon.so.0`.
- Trên một số bản phân phối tối giản cần thêm `libxkbcommon-x11-0` (Ubuntu/Debian) hoặc `libxkbcommon-x11` (Arch/Fedora).

Repo đã bật `RUST_FONTCONFIG_DLOPEN=1` trong `.cargo/config.toml`, nên **không cần** `pkg-config` hay header `fontconfig-dev` khi build.

Trên Linux hiện chưa có backend gõ toàn cục; cửa sổ cấu hình và engine vẫn chạy được. Backend IBus/Fcitx5 nằm trong giai đoạn 5.

### Windows

```powershell
cargo build --release -p vime-gui
.\target\release\vime-gui.exe
```

- Vime chạy **hai tiến trình**: daemon nền (`--minimized`) giữ hook + icon khay, và cửa sổ cài đặt Slint chỉ mở khi cần. Nhờ vậy Slint, OpenGL và cache font không nằm trong RAM lúc đang gõ.
- Cửa sổ cài đặt dùng renderer CPU của Slint (không mở OpenGL, không bật UIA) nên nhẹ RAM và không cần driver đồ họa.
- Hook `WH_KEYBOARD_LL` chạy ở thread riêng của daemon.
- `Alt+Z` bật/tắt tiếng Việt. Sự kiện do Vime tự chèn có cờ `LLKHF_INJECTED` nên không bị xử lý lại.
- Nhấp trái vào icon khay: chuyển giữa tiếng Việt và tiếng Anh (icon đổi giữa badge đỏ và badge xám).
- Nhấp phải vào icon khay: menu **Mở cài đặt** và **Thoát Vime**.
- Đóng cửa sổ (X) thoát tiến trình cài đặt; daemon vẫn chạy trong khay và gõ được. Thoát hẳn bằng menu khay.
- Cửa sổ cài đặt không có thanh tiêu đề của Windows (frameless): dải đầu màu vàng chính là title bar, có nút thu nhỏ/đóng vẽ sẵn và kéo được để di chuyển cửa sổ. Bốn góc cửa sổ được bo tròn và viền hairline theo đúng chuẩn Windows 11.
- Bật “Khởi động cùng Windows” trong tab Hệ thống: Vime thêm mục vào `HKCU\...\Run` và khởi động daemon nền (`--minimized`).
- Có thể cross-compile từ Linux nếu có `mingw-w64` (`cargo build --target x86_64-pc-windows-gnu`).
- Icon ứng dụng/khay được vẽ lại bằng `crates/vime-gui/assets/generate-icons.ps1` (xuất `vime.ico`, `vime-icon.png`, `vime-icon-en.png`, `vime-mark.png`, `tray-vi.rgba`, `tray-en.rgba`). `build.rs` nhúng `vime.ico` vào `.exe` qua `winresource`. Thiết kế là chữ `V` bo tròn, chia hai tông theo nét trái (nửa sáng vàng, nửa tối hổ phách), đặt trên ô bo góc đỏ có gradient chéo (sáng ở góc trên-trái, đậm ở góc dưới-phải). Icon khay và đầu cửa sổ cài đặt dùng badge nhỏ hơn cùng kiểu. Khi tắt tiếng Việt, toàn bộ icon chuyển sang tông xám.

## Cấu hình

Tệp TOML nằm tại:

- Linux: `~/.config/vime/config.toml`
- Windows: `%APPDATA%\vime\config.toml`

Ví dụ:

```toml
enabled = true
tone_style = "modern"
auto_restore = true
restore_priority = false
macros_enabled = true
toggle_hotkey = "Alt+Z"
fix_browser_omnibox = true
autostart = false
show_tray_indicator = true

[[macros]]
trigger = "vn"
replacement = "Việt Nam"
enabled = true
immediate = false
```

`tone_style` nhận `"modern"` hoặc `"traditional"`.

`fix_browser_omnibox` (mặc định `true`) sửa lỗi lặp chữ trên thanh địa chỉ các trình duyệt Chromium (Chrome, Edge, Brave, Cốc Cốc…): thay vì gửi Backspace thường — thứ chỉ xoá được phần gợi ý autocomplete đang bôi đen — Vime chọn ký tự bằng `Shift + ←` rồi xoá/gõ đè, áp dụng cho cả xoá thuần lẫn thay thế ký tự. Vime dùng UI Automation để nhận biết ô đang focus: chỉ thanh địa chỉ (class `OmniboxViewViews`) mới được áp dụng workaround, còn các ô nhập trong trang web giữ đường Backspace thường. Nếu không xác định được focus, Vime quay về hành vi cũ (áp dụng workaround cho toàn trình duyệt). Tắt tuỳ chọn này nếu vẫn gặp lỗi trong trình duyệt.

## Kiểm thử

```bash
cargo test --workspace
cargo check -p vime-windows --target x86_64-pc-windows-gnu
cargo check -p vime-gui --target x86_64-pc-windows-gnu
```

Bộ test hành vi nằm ở `crates/vime-core/tests/engine_tests.rs`, mô phỏng chính xác cách backend áp dụng `Step` vào vùng văn bản.

Ngoài ra `crates/vime-core/tests/telex_corpus.rs` kiểm tra toàn bộ **13 555 cách gõ Telex** được sinh từ bộ dữ liệu đối chiếu trong `crates/vime-core/data-src/`: mọi từ phải cho ra đúng chính tả, kể cả các thứ tự phím bất thường như `duwocdjw → được`.

## Giấy phép và ghi công

Mã nguồn Vime phát hành theo giấy phép MIT. Xem `LICENSE`.

Danh sách từ tiếng Anh trong `crates/vime-core/src/data/english_words.txt` được sinh từ bộ SCOWL (MIT-like); danh sách từ tiếng Việt tổng hợp thủ công, nguồn tại `crates/vime-core/data-src/`. Chi tiết trong `THIRD_PARTY_NOTICES.md`.
