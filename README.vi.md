<div align="center">

[English](./README.md) · **Tiếng Việt**

<br />

# 🎧 MotlySCL

### Trình Nghe Nhạc SoundCloud Thuần Native Rust Siêu Nhẹ Cho Windows

*Không Electron · Không WebView2 · Gọi thẳng `api-v2.soundcloud.com` · Hỗ trợ Go+ HQ (256kbps AAC)*

<br />

[![Rust](https://img.shields.io/badge/Rust-Thu%E1%BA%A7n%20Native-dea584?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Release](https://img.shields.io/github/v/release/motly-suana/MotlySCL?style=for-the-badge&color=FF5500)](https://github.com/motly-suana/MotlySCL/releases/latest)
[![UI](https://img.shields.io/badge/UI-eframe%20%2F%20egui%200.33-FF5500?style=for-the-badge)](https://github.com/emilk/egui)
[![Audio](https://img.shields.io/badge/Audio-rodio%200.22%20%2B%20Go%2B%20256k-1DB954?style=for-the-badge)](https://github.com/RustAudio/rodio)
[![Platform](https://img.shields.io/badge/N%E1%BB%81n%20t%E1%BA%A3ng-Windows%20x64-0078D6?style=for-the-badge&logo=windows&logoColor=white)](#t%E1%BA%A3i-xu%E1%BB%91ng)
[![Binary](https://img.shields.io/badge/File%20ch%E1%BA%A1y-7.7%20MB%20Static-181818?style=for-the-badge)](#ki%E1%BA%BFn-tr%C3%BAc--t%E1%BB%91i-%C6%B0u-ram)
[![License: MIT](https://img.shields.io/badge/Gi%E1%BA%A5y%20ph%C3%A9p-MIT-yellow?style=for-the-badge)](./LICENSE)

</div>

---

## ✨ Điểm Nổi Bật Của MotlySCL

Các ứng dụng desktop dùng Electron hoặc WebView2 thường ngốn **300–450 MB RAM** chỉ để chạy vỏ trình duyệt. **MotlySCL** loại bỏ hoàn toàn WebView/Electron và thay thế bằng một engine **Rust thuần native** sử dụng **`eframe` / `egui` (`glow`)** kết hợp **`rodio`**.

- ⚡ **Thuần Native Rust (`.exe` chỉ `7.7 MB`):** Một file thực thi tĩnh duy nhất cho Windows — không Electron, không WebView2, không OpenSSL, không cần kèm DLL rời.
- 🪶 **Kiến Trúc Siêu Nhẹ (~50 MB RAM mục tiêu):** Phát nhạc streaming qua buffer 64 KB, giới hạn chặt cache ảnh bìa (~3.4 MB), vẽ UI phản hồi và tự động thu gọn RAM qua Win32 `SetProcessWorkingSetSize` khi ẩn xuống khay hệ thống.
- 🎵 **Hỗ Trợ SoundCloud Go+ HQ:** Ưu tiên stream chất lượng cao **256kbps AAC (`aac_256k`)**, hỗ trợ đầy đủ `aac_160k`, `mp3_1_0`, và **Opus (`opus_0_0`)** thuần Rust cho cả progressive stream lẫn HLS fMP4 (`#EXT-X-MAP`), bọc `PanicSafeSource` + `panic = "unwind"` bảo vệ luồng phát nhạc.
- 🔒 **100% Mã Nguồn Mở & Gọi API Trực Tiếp:** Kết nối thẳng tới `https://api-v2.soundcloud.com` bằng chính `oauth_token` của bạn và tự động lấy `client_id` — **không qua server trung gian**, không theo dõi dữ liệu người dùng.
- 🎨 **Giao Diện Liquid Glass + `ytm-rs` Thuần Rust:** Nền ambient glow tự đổi màu mượt theo ảnh bìa đang phát, các bảng kính mờ bo tròn nổi + thanh Player dock có đổ bóng mềm, **100% icon vector sắc nét** (không dùng emoji thô), font `Segoe UI` Regular/Semibold/Bold chuẩn Windows, lưới thẻ Playlist có nút Play nổi, Hero header cho Likes/Playlist, màn hình Now Playing, Shuffle/Repeat và Toast thông báo nổi.
- 🪟 **Tích Hợp Sâu Windows:** Ẩn xuống **System Tray** khi đóng cửa sổ và điều khiển qua phím cứng **Media Keys** (Windows SMTC thông qua `souvlaki`).

---

## 🚀 Tính Năng Chính

| Nhóm | Chi tiết |
| :--- | :--- |
| **Thư viện & Phát nhạc** | Thanh **Search** toàn cục (dùng được ngay không cần đăng nhập), **Likes** dạng Hero, lưới thẻ **Playlists** + danh sách nhanh ở sidebar, **Queue**, màn hình **Now Playing**, **Shuffle** & **Repeat** (`Off` / `All` / `One`) |
| **Audio Engine Streaming** | Bắt đầu phát ngay sau khi tải **128 KB** đầu tiên qua `GrowingReader`, streaming liên tục bằng buffer **64 KB**, thanh tua xem trước thời gian khi rê chuột, chỉnh âm lượng, tự nối lại thiết bị audio và cách ly lỗi decoder bằng `PanicSafeSource` |
| **Disk Cache Nhạc** | Cache ổ đĩa LRU giới hạn tối đa **250 MB** kèm file metadata chất lượng `.q` (tự nâng cấp bản lưu nếu tài khoản có Go+ HQ) |
| **Ảnh Bìa & Ambient Glow** | Tải bất đồng bộ (tối đa `4` luồng), thu nhỏ về `128×128 RGBA` trong **LRU cache tối đa 48 ảnh** (~3 MB) + trích xuất màu chủ đạo cho nền sáng ambient (+ 1 ảnh hero `320×320` cho Now Playing) |
| **Điều Khiển Windows** | Menu **System Tray** (`Show / Hide`, `Play / Pause`, `Next Track`, `Previous Track`, `Quit`) + phím cứng **Media Keys** |
| **Phím Tắt Nhanh** | `Space` (Phát / Tạm dừng) · `Ctrl + Right` (Bài tiếp theo) · `Ctrl + Left` (Bài trước) *(hoạt động khi không nhập văn bản)* |
| **Chế Độ Portable** | Tự động dùng `config.json` & `cache\audio` cạnh `motly-scl.exe` nếu có sẵn; mặc định lưu trong `%APPDATA%` / `%LOCALAPPDATA%` |

---

## ⬇️ Tải Xuống

Bản dựng sẵn cho **Windows x64** (`motly-scl.exe` và `SHA256SUMS.txt`) được phát hành tại [GitHub Releases](https://github.com/motly-suana/MotlySCL/releases/latest) — tải về và chạy trực tiếp, không cần trình cài đặt hay WebView2 runtime.

---

## 🔑 Hướng Dẫn Lấy `oauth_token` Từ Trình Duyệt (F12)

MotlySCL không cần mở cửa sổ trình duyệt để đăng nhập. Bạn có thể **Search** ngay lập tức mà không cần token, hoặc dán `oauth_token` vào Sidebar để mở khóa **Likes**, **Playlists** và chất lượng **Go+ 256kbps AAC**:

1. Mở [soundcloud.com](https://soundcloud.com) trên trình duyệt và đăng nhập tài khoản của bạn.
2. Nhấn **`F12`** (hoặc `Ctrl + Shift + I`) để mở **Developer Tools**, chuyển sang tab **Network** *(hoặc **Application** → **Cookies**)*.
3. Tải lại trang hoặc bấm vào một request gửi tới `api-v2.soundcloud.com`, kiểm tra phần **Request Headers**:
   ```http
   Authorization: OAuth 2-298422-...
   ```
   *(Hoặc copy trực tiếp giá trị của cookie `oauth_token` tại domain `https://soundcloud.com`.)*
4. Copy chuỗi token (bỏ phần chữ `OAuth ` ở đầu), nhấn **Sign In** ở góc trên phải hoặc cuối Sidebar của MotlySCL và dán vào ô **`oauth_token`**.

### Vị Trí Lưu Cấu Hình & Cache

- **Mặc định trên Windows:**
  - Cấu hình: `%APPDATA%\MotlySCL\MotlySCL\config.json`
  - Cache nhạc: `%LOCALAPPDATA%\MotlySCL\MotlySCL\cache\audio`
- **Chế độ Portable:** Tạo một file `config.json` đặt cùng thư mục với `motly-scl.exe` để giữ toàn bộ cấu hình và `cache\audio` gọn trong cùng thư mục.

---

## 🏗️ Kiến Trúc & Tối Ưu RAM

Toàn bộ crate đều là thuần Rust (`reqwest` dùng `rustls-tls`, `opus-decoder` thuần Rust, `rodio` + `symphonia`), cho phép biên dịch chéo tĩnh sang Windows mà không phụ thuộc OpenSSL hay WebView2.

```text
desktop/
├── Cargo.toml                  # Cấu hình crate & profile release (opt-level="s", lto=true, panic="unwind")
├── .cargo/config.toml          # Cấu hình linker cross-compile Windows GNU
└── src/
    ├── main.rs                 # Điểm khởi chạy, panic hook crash.log, Tokio runtime (2 workers)
    ├── config.rs               # Đọc/ghi AppConfig dạng atomic (AppData hoặc Portable)
    ├── models.rs               # Kiểu dữ liệu Track, Playlist, Queue, RepeatMode, Toast, Stream
    ├── api/
    │   ├── auth.rs             # Tự động lấy client_id & xác thực /me + trạng thái Go+
    │   ├── catalog.rs          # Search, Likes (GET/PUT/DELETE), Playlists & batch tracks
    │   └── stream.rs           # Go+ HQ (aac_256k -> aac_160k -> mp3_1_0 -> opus_0_0) & HLS
    ├── audio/
    │   ├── cache.rs            # GrowingReader, ngưỡng phát 128 KB, cache ổ đĩa LRU 250 MB
    │   ├── decode.rs           # Buffer 64 KB + PanicSafeSource (MP3/AAC/Vorbis/Opus thuần Rust)
    │   ├── engine.rs           # Điều khiển phát nhạc, tua, âm lượng, tự nối lại thiết bị audio
    │   └── media_keys.rs       # Hỗ trợ Windows SMTC Media Keys qua souvlaki + COM init
    ├── artwork/mod.rs          # Tải ảnh bất đồng bộ + LRU cache 48 ảnh + trích xuất màu ambient
    ├── platform/tray.rs        # Windows System Tray & giải phóng RAM qua SetProcessWorkingSetSize
    └── ui/                     # Giao diện Liquid Glass + ytm-rs (theme, icons, widgets, views, modal)
```

### Chi Tiết Các Lớp Tối Ưu Bộ Nhớ

| Thành phần | Giải pháp kỹ thuật | Hiệu quả bộ nhớ |
| :--- | :--- | :--- |
| **Vỏ giao diện** | Dùng `eframe` / `egui` (`glow`) thay cho Electron / WebView2 | Loại bỏ ~200–350 MB RAM từ Chromium |
| **Phát âm thanh** | `BufReader` / `BufWriter` 64 KB + cửa sổ HLS tối đa 2 segment | Không giải mã toàn bộ bài hát vào RAM |
| **Ảnh bìa** | Thu nhỏ `128×128 RGBA`, giới hạn cứng `48` ảnh LRU (+ 1 ảnh hero) | Cố định tối đa ~3.4 MB bộ nhớ ảnh |
| **Vòng lặp vẽ UI** | Vẽ phản hồi (chỉ hoạt ảnh khi phát & hiển thị; `0 Hz` khi tạm dừng/ẩn tray) | Gần như không tiêu tốn CPU/GPU khi chờ |
| **System Tray** | Bấm nút X thu gọn xuống tray + gọi Win32 `SetProcessWorkingSetSize` | Giải phóng working-set RAM ngay khi chạy nền |

---

## 🛠️ Tự Build Từ Mã Nguồn

### Cross-Compile Sang Windows `.exe` Từ Linux

Cài `mingw-w64` và thêm target `x86_64-pc-windows-gnu` cho Rust:

```bash
# Ubuntu / Debian / GitHub Codespaces
sudo apt-get update && sudo apt-get install -y mingw-w64
rustup target add x86_64-pc-windows-gnu

# Kiểm tra, chạy test, clippy và build file .exe release (7.7 MB)
cd desktop
cargo check --target x86_64-pc-windows-gnu
cargo test
cargo clippy --target x86_64-pc-windows-gnu --all-targets -- -D warnings
cargo build --release --target x86_64-pc-windows-gnu
```

File đầu ra: `desktop/target/x86_64-pc-windows-gnu/release/motly-scl.exe`

### Build Trực Tiếp Trên Windows

```powershell
cd desktop
cargo build --release
```

File đầu ra: `desktop\target\release\motly-scl.exe`

---

## 📄 Giấy Phép & Tri Ân

Dự án phát hành theo giấy phép mã nguồn mở [MIT License](./LICENSE).

Core API & auth logic adapted from LazerProOk1/soundcloud_mod (MIT License).
