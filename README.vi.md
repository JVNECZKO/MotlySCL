<div align="center">

<img src="desktop/assets/icon.png" alt="MotlySCL" width="84" height="84" />

# MotlySCL

**Trình nghe nhạc SoundCloud thuần Native Rust siêu nhẹ cho Windows, hỗ trợ đầy đủ SoundCloud Go+ HQ.**

[English](README.md) · [Tiếng Việt](README.vi.md) · [Tải bản phát hành mới nhất](https://github.com/motly-suana/MotlySCL/releases/latest)

</div>

---

<p align="center">
  <img src="docs/preview-library.png" alt="Giao diện Thư viện MotlySCL" width="100%" />
</p>

## Tổng quan

MotlySCL là ứng dụng nghe nhạc SoundCloud độc lập cho Windows được viết hoàn toàn bằng Native Rust (`winit` + `glutin` + `egui_glow`/`egui` OpenGL, `rodio`/`symphonia` và `rustls`). Ứng dụng loại bỏ hoàn toàn Electron, Chromium, WebView2 cũng như vòng lặp poll của `eframe` — giữ mức tiêu thụ RAM thấp, triệt tiêu quay vòng CPU khi ẩn xuống khay hệ thống và phát trực tiếp luồng nhạc chất lượng cao từ SoundCloud.

- **Đăng nhập phân theo trình duyệt & Motly Auth API chính chủ:** Hỗ trợ **Đăng nhập 1-click qua trình duyệt (Browser Allow)** qua máy chủ OAuth 2.1 + PKCE chính thức ([`motlysuana.org`](https://motlysuana.org), tự động chuyển máy chủ dự phòng hoặc chọn thủ công khi cần), **tự động nhập cookie Firefox / Zen / LibreWolf**, dán thông minh từ Cookie header / cURL / JSON, hoặc nhập trực tiếp `oauth_token` kết nối tới `api-v2.soundcloud.com` qua TLS (`rustls`).
- **Hỗ trợ trọn vẹn SoundCloud Go+ HQ & Encrypted HLS + DRM Fallback:** Phát nhạc Go+ AAC 256kbps/160kbps, MP3, Ogg Opus thuần Rust, tự giải mã **AES-128-CBC `encrypted-hls`**, xử lý master playlist `#EXT-X-STREAM-INF` và tách audio MPEG-TS PES, kèm cơ chế tự động chuyển luồng dự phòng Go+ DRM khi bài hát dùng Widevine/PlayReady CENC.
- **Tua không khóa âm thanh & tự khôi phục WASAPI:** Tua trước khi nạp sink (`64 KB` cache đĩa + nhảy segment HLS `#EXTINF`, HTTP `206` Range, đồng bộ header Ogg Opus) loại bỏ triệt để tình trạng mất tiếng vĩnh viễn sau khi tua và tự động nối lại đầu ra âm thanh khi thiết bị gặp sự cố.
- **Hồ sơ Nghệ sĩ, Tìm kiếm Người dùng & Liquid Glass UI:** Bấm vào tên nghệ sĩ ở mọi danh sách bài hát, thanh phát, Now Playing hoặc Playlist để xem trang Profile đầy đủ (`Popular`, `Tracks`, `Playlists & Albums`, `Likes`, `Follow`), chuyển chế độ tìm kiếm `Tracks | Artists & Users` cùng các khối Liquid Glass bo góc (`20px`/`22px`) trên nền động 3 sắc độ trích xuất từ ảnh bìa và chuẩn hóa Unicode NFC tiếng Việt.
- **Zero-Spin System Tray & Thu hồi RAM khi ẩn:** Chạy thuần `ControlFlow::Wait`/`WaitUntil` với bộ điều khiển phát nhạc nền lo chuyển bài, phím Media (SMTC) và nút điều khiển System Tray; khi ẩn cửa sổ sẽ giải phóng texture GPU tạm và gọi cắt working set Windows (`K32EmptyWorkingSet`) để CPU và RAM ở mức tối thiểu.

---

## Hình ảnh giao diện

### Màn hình Now Playing

Sân khấu Now Playing Liquid Glass trượt mượt trên lớp nền chuyển động 3 màu lấy từ ảnh bìa bài hát, kết hợp danh sách phát tiếp theo (Up Next) ngay bên cạnh.

<p align="center">
  <img src="docs/preview-nowplaying.png" alt="Màn hình Now Playing MotlySCL" width="100%" />
</p>

### Trang Hồ sơ Nghệ sĩ (Artist Profile)

Nhấp vào tên nghệ sĩ ở mọi bài hát, thanh phát nhạc hoặc chế độ tìm kiếm Nghệ sĩ để mở trang Profile Liquid Glass đầy đủ huy hiệu xác minh, số người theo dõi, nút Follow, các mục `Popular` / `Tracks` / `Playlists & Albums` / `Likes` và phát nhạc trực tiếp.

<p align="center">
  <img src="docs/preview-profile.png" alt="Trang Hồ sơ Nghệ sĩ MotlySCL" width="100%" />
</p>

### Bộ cân bằng âm thanh 10 dải (Equalizer) & Cài đặt

Bộ lọc RBJ biquad 10 dải thuần Rust áp dụng trực tiếp theo thời gian thực không cần tải lại bài, có biểu đồ đáp tuyến tần số, chống méo tiếng tự động (Auto-Headroom), 8 preset dựng sẵn, đổi thiết bị đầu ra âm thanh trực tiếp, chỉnh tốc độ phát (`0.50x` đến `2.00x`), tuỳ chỉnh nền/màu nhấn và quản lý bộ nhớ đệm đĩa.

<p align="center">
  <img src="docs/preview-equalizer.png" alt="Bộ Equalizer 10 dải MotlySCL" width="100%" />
</p>

---

## Tính năng chính

| Nhóm tính năng | Chi tiết |
| :--- | :--- |
| **Bộ phát âm thanh** | Streaming qua bộ đệm đĩa (`64 KB`), Go+ 256kbps/160kbps AAC, MP3, Ogg Opus thuần Rust, giải mã AES-128-CBC `encrypted-hls`, tách audio MPEG-TS PES, Go+ DRM fallback, tua bất đồng bộ chống mất tiếng hoàn toàn, LRU cache ảnh bìa 28 mục, tự khôi phục thiết bị WASAPI |
| **DSP & Điều khiển** | Equalizer 10 dải (`31 Hz`–`16 kHz`) kèm Auto-Headroom và 8 preset, chọn thiết bị đầu ra `cpal` trực tiếp, tốc độ phát (`0.50x`–`2.00x`), Phát ngẫu nhiên (Shuffle), Lặp lại (Off / All / One) |
| **Thư viện, Tìm kiếm & Profile** | Tìm kiếm bài hát & **Nghệ sĩ / Người dùng** có phân trang, trang **Hồ sơ Nghệ sĩ** (`Popular`, `Tracks`, `Playlists & Albums`, `Likes`, nút Follow), danh sách Liked Tracks lọc nhanh & đồng bộ Thích/Bỏ thích, duyệt Playlists/Albums, quản lý hàng đợi Queue |
| **Giao diện & Ngôn ngữ** | Hỗ trợ song ngữ (**English** mặc định / **Tiếng Việt** chuyển tức thì cả menu System Tray), các khối nổi Liquid Glass (`20px`/`22px`, viền phản chiếu, chuyển động mượt), nền chuyển động 3 màu theo ảnh bìa (`Live Backdrop`), Static Cover Blur, Ambient Glow, Solid Dark, thanh chỉnh độ sáng, màu nhấn tự động hoặc cố định, mật độ Compact/Cozy, thanh tiêu đề không viền |
| **Tích hợp Windows** | System Tray không quay vòng (`ControlFlow::Wait`, giải phóng texture GPU & cắt working set khi ẩn), ẩn khi bấm đóng, hỗ trợ phím Media phần cứng & Windows SMTC, biểu tượng nhúng trực tiếp vào `.exe`, chế độ Portable qua `config.json`, nhật ký lỗi `crash.log` |

---

## Hướng dẫn sử dụng nhanh

1. Tải tệp `motly-scl.exe` tại trang [Releases](https://github.com/motly-suana/MotlySCL/releases/latest) (một tệp chạy Windows x64 duy nhất, không cần cài đặt).
2. Mở `motly-scl.exe`. Bạn có thể tìm kiếm và nghe ngay các bài hát công khai, hoặc đăng nhập để đồng bộ Liked Tracks, Playlists và phát nhạc chất lượng Go+ HQ.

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

Phát hành theo [Giấy phép MIT](LICENSE).

Core API & auth logic adapted from LazerProOk1/soundcloud_mod (MIT License).
