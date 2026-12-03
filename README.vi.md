<div align="center">

<img src="desktop/assets/icon.png" alt="MotlySCL" width="84" height="84" />

# MotlySCL

**Trình nghe nhạc SoundCloud thuần Native Rust siêu nhẹ cho Windows.**

[English](README.md) · [Tiếng Việt](README.vi.md) · [Trang chủ](https://motlysuana.org) · [Tải bản phát hành mới nhất](https://github.com/motly-suana/MotlySCL/releases/latest) · [Auth API](https://github.com/motly-suana/motly-auth-api)

<p>
  <a href="https://motlysuana.org"><img src="https://img.shields.io/badge/Website-motlysuana.org-FF5C1A?style=for-the-badge&logo=googlechrome&logoColor=white" alt="Trang chủ" /></a>
  <a href="https://github.com/motly-suana/MotlySCL/releases/latest"><img src="https://img.shields.io/github/v/release/motly-suana/MotlySCL?style=for-the-badge&color=FF5C1A&label=Ph%C3%A1t%20h%C3%A0nh" alt="Bản phát hành mới nhất" /></a>
  <a href="desktop/Cargo.toml"><img src="https://img.shields.io/badge/Thu%E1%BA%A7n_Rust-OpenGL_%C2%B7_egui-18161F?style=for-the-badge&logo=rust&logoColor=FF5C1A" alt="Thuần Rust OpenGL" /></a>
  <a href="#%C4%91o-%C4%91%E1%BA%A1c-hi%E1%BB%87u-n%C4%83ng--m%E1%BB%A9c-chi%E1%BA%BFm-t%C3%A0i-nguy%C3%AAn"><img src="https://img.shields.io/badge/RAM-5.2_MB_%E1%BA%A8n_%C2%B7_35.2_MB_Ph%C3%A1t-10B981?style=for-the-badge" alt="5.2 MB RAM khay hệ thống" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/Gi%E1%BA%A5y_ph%C3%A9p-GPL--3.0-5B62E8?style=for-the-badge" alt="Giấy phép GPL-3.0" /></a>
</p>

<p>
  <a href="https://www.opensourcealternatives.to"><img src="https://www.opensourcealternatives.to/badge-osa.svg" alt="As seen on Open Source Alternatives" /></a>
</p>

<p>
  <sub>
    <a href="https://github.com/topics/rust"><code>#rust</code></a> ·
    <a href="https://github.com/topics/soundcloud"><code>#soundcloud</code></a> ·
    <a href="https://github.com/topics/soundcloud-client"><code>#soundcloud-client</code></a> ·
    <a href="https://github.com/topics/music-player"><code>#music-player</code></a> ·
    <a href="https://github.com/topics/egui"><code>#egui</code></a> ·
    <a href="https://github.com/topics/rodio"><code>#rodio</code></a> ·
    <a href="https://github.com/topics/windows"><code>#windows</code></a> ·
    <a href="https://github.com/topics/native-app"><code>#native-app</code></a> ·
    <a href="https://github.com/topics/no-electron"><code>#no-electron</code></a> ·
    <a href="https://github.com/topics/gplv3"><code>#gplv3</code></a>
  </sub>
</p>

</div>

---

<p align="center">
  <img src="docs/showcase-hero.png" alt="MotlySCL Showcase — Thư viện, Now Playing, Hồ sơ Nghệ sĩ và Equalizer 10 dải" width="100%" />
</p>

## Đo đạc hiệu năng & Mức chiếm tài nguyên

| | **MotlySCL (`v1.6.0`)** | SoundCloud Web (Tab trình duyệt) | Ứng dụng Electron / WebView2 |
| :--- | :--- | :--- | :--- |
| **RAM (Thu nhỏ xuống Khay hệ thống)** | **5.2 MB** (`0%` CPU) | Tiến trình trình duyệt vẫn chạy nền | Runtime Chromium / WebView2 vẫn thường trực |
| **RAM (Đang phát nhạc trực tiếp)** | **35.2 MB** (`0%` CPU) | Nguyên tab trình duyệt + JS VM + media stack | Tiến trình trình duyệt nhúng + âm thanh |
| **Tệp tải xuống (Windows)** | **8.64 MiB** (1 tệp `.exe` duy nhất) | Cần có trình duyệt | Bộ cài kèm runtime đầy đủ |
| **Dung lượng trên ổ đĩa** | **~8.64 MiB** (Portable, không cần cài) | Bộ cài trình duyệt + cache | Runtime + tài nguyên web đóng gói |
| **Chạy nhân trình duyệt bên trong** | **Không** (Thuần Native Rust OpenGL) | Có | Có |

| Trạng thái | Ảnh chụp thực tế Windows Task Manager |
| :--- | :--- |
| **Ẩn xuống Khay hệ thống** (`5.2 MB` · `0%` CPU) | <img src="docs/ram-tray.png" alt="Mức RAM MotlySCL khi ẩn xuống khay hệ thống: 5.2 MB, 0% CPU" width="686" /> |
| **Đang phát nhạc** (`35.2 MB` · `0%` CPU) | <img src="docs/ram-playing.png" alt="Mức RAM MotlySCL khi đang phát nhạc: 35.2 MB, 0% CPU" width="685" /> |

<sub><b>Ghi chú:</b> Các thông số RAM & CPU trên được đo trực tiếp bằng Windows Task Manager trên <b>Windows 11 Pro PC</b> với bản phát hành Portable <code>motly-scl.exe</code> (<code>v1.6.0</code>).</sub>

---

## Tổng quan

MotlySCL là ứng dụng nghe nhạc SoundCloud độc lập cho Windows được viết hoàn toàn bằng Native Rust (`winit` + `glutin` + `egui_glow`/`egui` OpenGL, `rodio`/`symphonia` và `rustls`). Ứng dụng loại bỏ hoàn toàn Electron, Chromium, WebView2 cũng như vòng lặp poll của `eframe` — giữ mức tiêu thụ RAM thấp, triệt tiêu quay vòng CPU khi ẩn xuống khay hệ thống và phát trực tiếp luồng nhạc chất lượng cao từ SoundCloud.

- **Đăng nhập phân theo trình duyệt & Motly Auth API chính chủ:** Hỗ trợ **Đăng nhập 1-click qua trình duyệt (Browser Allow)** qua máy chủ OAuth 2.1 + PKCE chính thức ([`motlysuana.org`](https://motlysuana.org), tự động chuyển máy chủ dự phòng hoặc chọn thủ công khi cần), **tự động nhập cookie Firefox / Zen / LibreWolf**, dán thông minh từ Cookie header / cURL / JSON, hoặc nhập trực tiếp `oauth_token` kết nối tới `api-v2.soundcloud.com` qua TLS (`rustls`).
- **Âm thanh chất lượng cao & HLS thuần Rust:** Tự chọn luồng phát phù hợp theo quyền tài khoản SoundCloud của bạn (hỗ trợ cả tài khoản Go+, AAC lên đến 256kbps/160kbps, MP3, Ogg Opus, giải mã **AES-128-CBC `encrypted-hls`**, master playlist `#EXT-X-STREAM-INF` và tách audio MPEG-TS PES).
- **Tua không khóa âm thanh & tự khôi phục WASAPI:** Tua trước khi nạp sink (`64 KB` cache đĩa + nhảy segment HLS `#EXTINF`, HTTP `206` Range, đồng bộ header Ogg Opus) loại bỏ triệt để tình trạng mất tiếng vĩnh viễn sau khi tua và tự động nối lại đầu ra âm thanh khi thiết bị gặp sự cố.
- **Hồ sơ Nghệ sĩ, Tìm kiếm Người dùng & Liquid Glass UI:** Bấm vào tên nghệ sĩ ở mọi danh sách bài hát, thanh phát, Now Playing hoặc Playlist để xem trang Profile đầy đủ (`Popular`, `Tracks`, `Playlists & Albums`, `Likes`, `Follow`), chuyển chế độ tìm kiếm `Tracks | Artists & Users` cùng các khối Liquid Glass bo góc (`20px`/`22px`) trên nền động 3 sắc độ trích xuất từ ảnh bìa và chuẩn hóa Unicode NFC tiếng Việt.
- **Zero-Spin System Tray & Thu hồi RAM khi ẩn:** Chạy thuần `ControlFlow::Wait`/`WaitUntil` với bộ điều khiển phát nhạc nền lo chuyển bài, phím Media (SMTC) và nút điều khiển System Tray; khi ẩn cửa sổ sẽ giải phóng texture GPU tạm và gọi cắt working set Windows (`K32EmptyWorkingSet`) để CPU và RAM ở mức tối thiểu.

---

## Hình ảnh giao diện tổng quan

Tổng hợp 4 khu vực chính trong cùng không gian **Liquid Glass** — **Thư viện & Playlists**, **Hồ sơ Nghệ sĩ xác minh**, **Equalizer 10 dải**, và **Cài đặt Tài khoản & Khay hệ thống**:

<p align="center">
  <img src="docs/showcase-features.png" alt="Tổng hợp giao diện MotlySCL — Thư viện, Hồ sơ Nghệ sĩ, Equalizer 10 dải, Tài khoản và Khay hệ thống" width="100%" />
</p>

<details>
<summary>Xem từng ảnh chi tiết ở độ phân giải gốc</summary>

- **Thư viện & Liked Tracks:** [docs/preview-library.png](docs/preview-library.png)
- **Màn hình Now Playing & Up Next:** [docs/preview-nowplaying.png](docs/preview-nowplaying.png)
- **Trang Hồ sơ Nghệ sĩ:** [docs/preview-profile.png](docs/preview-profile.png)
- **Bộ cân bằng Equalizer 10 dải:** [docs/preview-equalizer.png](docs/preview-equalizer.png)

</details>

---

## Tính năng chính

| Nhóm tính năng | Chi tiết |
| :--- | :--- |
| **Bộ phát âm thanh** | Streaming qua bộ đệm đĩa (`64 KB`), AAC 256kbps/160kbps (theo gói tài khoản, hỗ trợ cả Go+), MP3, Ogg Opus thuần Rust, giải mã AES-128-CBC `encrypted-hls` & MPEG-TS PES, tua bất đồng bộ chống mất tiếng hoàn toàn, LRU cache ảnh bìa 28 mục, tự khôi phục thiết bị WASAPI |
| **DSP & Điều khiển** | Equalizer 10 dải (`31 Hz`–`16 kHz`) kèm Auto-Headroom và 8 preset, chọn thiết bị đầu ra `cpal` trực tiếp, tốc độ phát (`0.50x`–`2.00x`), Phát ngẫu nhiên (Shuffle), Lặp lại (Off / All / One) |
| **Thư viện, Tìm kiếm & Profile** | Tìm kiếm bài hát & **Nghệ sĩ / Người dùng** có phân trang, trang **Hồ sơ Nghệ sĩ** (`Popular`, `Tracks`, `Playlists & Albums`, `Likes`, nút Follow), danh sách Liked Tracks lọc nhanh & đồng bộ Thích/Bỏ thích, duyệt Playlists/Albums, quản lý hàng đợi Queue |
| **Giao diện & Ngôn ngữ** | Hỗ trợ song ngữ (**English** mặc định / **Tiếng Việt** chuyển tức thì cả menu System Tray), các khối nổi Liquid Glass (`20px`/`22px`, viền phản chiếu, chuyển động mượt), nền chuyển động 3 màu theo ảnh bìa (`Live Backdrop`), Static Cover Blur, Ambient Glow, Solid Dark, thanh chỉnh độ sáng, màu nhấn tự động hoặc cố định, mật độ Compact/Cozy, thanh tiêu đề không viền |
| **Tích hợp Windows** | System Tray không quay vòng (`ControlFlow::Wait`, giải phóng texture GPU & cắt working set khi ẩn), ẩn khi bấm đóng, hỗ trợ phím Media phần cứng & Windows SMTC, biểu tượng nhúng trực tiếp vào `.exe`, chế độ Portable qua `config.json`, nhật ký lỗi `crash.log` |

---

## Hướng dẫn sử dụng nhanh

1. Tải tệp `motly-scl.exe` tại trang [Releases](https://github.com/motly-suana/MotlySCL/releases/latest) (một tệp chạy Windows x64 duy nhất, không cần cài đặt).
2. Mở `motly-scl.exe`. Bạn có thể tìm kiếm và nghe ngay các bài hát công khai, hoặc đăng nhập để đồng bộ Liked Tracks, Playlists và nghe chất lượng âm thanh theo tài khoản SoundCloud của bạn (hỗ trợ cả Go+).

### Đăng nhập (Phân theo trình duyệt & Motly Auth API)

Vào **Settings -> Account & General** (hoặc bấm **Sign in with SoundCloud** ở tab Likes/Playlists) và chọn đúng tab trình duyệt của bạn:

1. **Chrome / Edge / Brave & Mọi trình duyệt (Khuyên dùng):** Bấm **Sign in with SoundCloud (Browser Allow)** để xác thực qua máy chủ chính `https://motlysuana.org` (tự động chuyển sang máy chủ dự phòng khi cần, hoặc bấm **Use Backup Auth Server** để chọn thủ công).
2. **Firefox / Zen / LibreWolf / Floorp / Waterfox:** Bấm **Auto-Import Firefox / Zen Cookie** để đọc bản sao tạm an toàn lấy `oauth_token` trực tiếp mà không khóa trình duyệt.
3. **Nhập Token thủ công (`oauth_token` / Smart Paste qua F12):** Đăng nhập [soundcloud.com](https://soundcloud.com), nhấn `F12` -> **Application** (Chrome/Edge) hoặc **Storage** (Firefox) -> **Cookies**, sao chép `oauth_token` (hoặc dán nguyên chuỗi Cookie / cURL / JSON) rồi bấm **Sign In**.

Thông tin đăng nhập được lưu cục bộ tại `%APPDATA%\MotlySCL\MotlySCL\config\config.json` (hoặc ngay cạnh `motly-scl.exe` nếu bạn tạo sẵn tệp `config.json` cùng thư mục để dùng chế độ Portable).

---

## Phím tắt

| Phím tắt | Chức năng |
| :--- | :--- |
| `Space` | Phát / Tạm dừng |
| `Ctrl + Mũi tên phải` | Bài tiếp theo |
| `Ctrl + Mũi tên trái` | Bài trước (hoặc phát lại từ đầu nếu quá 3 giây) |
| `Ctrl + F` | Trỏ nhanh vào thanh tìm kiếm |
| `Esc` | Đóng màn hình Now Playing |
| Phím Media phần cứng | Phát, Tạm dừng, Bài sau, Bài trước, Tua (hoạt động cả khi ẩn xuống khay hệ thống) |

---

## Biên dịch từ mã nguồn

MotlySCL sử dụng hoàn toàn các thư viện thuần Rust (`rustls-tls`, không phụ thuộc OpenSSL/native-tls), hỗ trợ biên dịch trực tiếp trên Windows hoặc cross-compile từ Linux.

### Cross-compile tệp `.exe` cho Windows từ Linux

```bash
sudo apt-get install -y mingw-w64
rustup target add x86_64-pc-windows-gnu

cd desktop
cargo test
cargo build --release --target x86_64-pc-windows-gnu
```

Tệp thực thi đầu ra: `desktop/target/x86_64-pc-windows-gnu/release/motly-scl.exe`

---

## Giấy phép

MotlySCL (`Copyright (C) 2026 Motlysuana`) được phát hành theo **[Giấy phép Công cộng GNU phiên bản 3 (GPLv3)](LICENSE)**.

Phần logic API SoundCloud nền tảng, xác thực và cảm hứng thiết kế kế thừa từ [`LazerProOk1/soundcloud_mod`](https://github.com/LazerProOk1/soundcloud_mod) được giữ nguyên thông báo bản quyền theo **[Giấy phép MIT gốc của tác giả cũ](THIRD_PARTY_NOTICES.md)**.
