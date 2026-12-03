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

- **100% Mã nguồn mở, kết nối trực tiếp:** Gọi thẳng tới `api-v2.soundcloud.com` qua TLS (`rustls`) dùng chung một HTTP client pool, không qua máy chủ trung gian, không theo dõi người dùng.
- **Hỗ trợ SoundCloud Go+ HQ & Tua không khựng bài chưa cache:** Tự động thương lượng chất lượng cao nhất (HLS fMP4 AAC 256kbps/160kbps, MP3 và Ogg Opus thuần Rust), streaming trực tiếp qua bộ đệm đĩa (`64 KB`) và tua bất đồng bộ tức thì (nhảy thẳng segment `#EXTINF` HLS, HTTP `206` Range hoặc đồng bộ header Ogg Opus) nên không bị treo UI (`Not Responding`).
- **Giao diện Liquid Glass & Nền động theo ảnh bìa:** Các khối nổi bo góc mềm (`20px`/`22px`) với viền ánh sáng phản chiếu trên nền chuyển động 3 sắc độ trích xuất bằng k-means từ ảnh bìa bài hát (lấy cảm hứng từ `ytm-rs` và `LazerProOk1/soundcloud_mod`), kèm hiệu ứng trượt tab, màn hình Now Playing trượt mượt, biểu tượng vector Lucide và chuẩn hoá Unicode NFC hiển thị tiếng Việt sắc nét.
- **Zero-Spin System Tray & Thu hồi RAM khi ẩn:** Chạy thuần `ControlFlow::Wait`/`WaitUntil` với bộ điều khiển phát nhạc nền lo chuyển bài, phím Media (SMTC) và nút điều khiển System Tray; khi ẩn cửa sổ sẽ giải phóng texture GPU tạm và gọi cắt working set Windows (`K32EmptyWorkingSet`) để CPU và RAM ở mức tối thiểu.

---

## Hình ảnh giao diện

### Màn hình Now Playing

Sân khấu Now Playing Liquid Glass trượt mượt trên lớp nền chuyển động 3 màu lấy từ ảnh bìa bài hát, kết hợp danh sách phát tiếp theo (Up Next) ngay bên cạnh.

<p align="center">
  <img src="docs/preview-nowplaying.png" alt="Màn hình Now Playing MotlySCL" width="100%" />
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
| **Bộ phát âm thanh** | Streaming qua bộ đệm đĩa (`64 KB` buffer), SoundCloud Go+ 256kbps AAC / 160kbps AAC / MP3 / Ogg Opus thuần Rust, tua bất đồng bộ tức thì cho bài chưa cache (nhảy segment HLS `#EXTINF` / HTTP Range / Ogg Opus), LRU cache ảnh bìa giới hạn 28 mục, cô lập lỗi giải mã, tự khôi phục thiết bị |
| **DSP & Điều khiển** | Equalizer 10 dải (`31 Hz`–`16 kHz`) kèm Auto-Headroom và 8 preset, chọn thiết bị đầu ra `cpal` trực tiếp, tốc độ phát (`0.50x`–`2.00x`), Phát ngẫu nhiên (Shuffle), Lặp lại (Off / All / One) |
| **Thư viện & Tìm kiếm** | Tìm kiếm bài hát SoundCloud có phân trang, danh sách Liked Tracks hỗ trợ lọc nhanh và đồng bộ Thích/Bỏ thích, duyệt Playlists dạng lưới & chi tiết đầy đủ bài hát, quản lý hàng đợi Queue |
| **Giao diện** | Các khối nổi Liquid Glass (`20px`/`22px`, viền phản chiếu, chuyển động mượt), nền chuyển động 3 màu theo ảnh bìa (`Live Backdrop`), Static Cover Blur, Ambient Glow, Solid Dark, thanh chỉnh độ sáng, màu nhấn tự động hoặc cố định, mật độ Compact/Cozy, thanh tiêu đề không viền |
| **Tích hợp Windows** | System Tray không quay vòng (`ControlFlow::Wait`, giải phóng texture GPU & cắt working set khi ẩn), ẩn khi bấm đóng, hỗ trợ phím Media phần cứng & Windows SMTC, biểu tượng nhúng trực tiếp vào `.exe`, chế độ Portable qua `config.json`, nhật ký lỗi `crash.log` |

---

## Hướng dẫn sử dụng nhanh

1. Tải tệp `motly-scl.exe` tại trang [Releases](https://github.com/motly-suana/MotlySCL/releases/latest) (một tệp chạy Windows x64 duy nhất, không cần cài đặt).
2. Mở `motly-scl.exe`. Bạn có thể tìm kiếm và nghe ngay các bài hát công khai, hoặc đăng nhập để đồng bộ Liked Tracks, Playlists và phát nhạc chất lượng Go+ HQ.

### Cách lấy `oauth_token` từ trình duyệt

MotlySCL đăng nhập trực tiếp không cần nhúng trình duyệt WebView:

1. Mở [soundcloud.com](https://soundcloud.com) trên trình duyệt và đăng nhập tài khoản của bạn.
2. Nhấn `F12` để mở Công cụ nhà phát triển (DevTools).
3. Vào mục **Application** (Chrome/Edge) hoặc **Storage** (Firefox) -> **Cookies** -> `https://soundcloud.com`.
4. Sao chép giá trị của cookie `oauth_token` (dạng `2-xxxxxx-xxxxxxxx-xxxxxxxxxxxxxx`).
5. Trong MotlySCL, mở **Settings -> Account & General**, dán mã vào ô nhập và nhấn **Sign In**.

Token được lưu cục bộ tại `%APPDATA%\MotlySCL\MotlySCL\config\config.json` (hoặc ngay cạnh `motly-scl.exe` nếu bạn tạo sẵn tệp `config.json` cùng thư mục để dùng chế độ Portable).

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
