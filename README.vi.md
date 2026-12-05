<div align="center">

<img src="desktop/assets/icon.png" alt="MotlySCL" width="84" height="84" />

# MotlySCL

**Trình nghe nhạc SoundCloud thuần Native Rust siêu nhẹ cho Windows &amp; Linux.**

[English](README.md) · [Tiếng Việt](README.vi.md) · [Chính sách Bảo mật (`SECURITY.md`)](SECURITY.md) · [Lộ trình v2.0](#l%E1%BB%99-tr%C3%ACnh-ph%C3%A1t-tri%E1%BB%83n-t%E1%BB%9Bi-v20) · [Trang chủ](https://motlysuana.org) · [Tải bản phát hành mới nhất](https://github.com/motly-suana/MotlySCL/releases/latest) · [Mã nguồn Auth API](https://github.com/motly-suana/motly-auth-api)

<p>
  <a href="https://motlysuana.org"><img src="https://img.shields.io/badge/Website-motlysuana.org-FF5C1A?style=for-the-badge&logo=googlechrome&logoColor=white" alt="Trang chủ" /></a>
  <a href="https://github.com/motly-suana/MotlySCL/releases/latest"><img src="https://img.shields.io/github/v/release/motly-suana/MotlySCL?style=for-the-badge&color=FF5C1A&label=Ph%C3%A1t%20h%C3%A0nh" alt="Bản phát hành mới nhất" /></a>
  <a href="desktop/Cargo.toml"><img src="https://img.shields.io/badge/Thu%E1%BA%A7n_Rust-OpenGL_%C2%B7_egui-18161F?style=for-the-badge&logo=rust&logoColor=FF5C1A" alt="Thuần Rust OpenGL" /></a>
  <a href="#%C4%91o-%C4%91%E1%BA%A1c-hi%E1%BB%87u-n%C4%83ng--m%E1%BB%A9c-chi%E1%BA%BFm-t%C3%A0i-nguy%C3%AAn"><img src="https://img.shields.io/badge/RAM-2.0%E2%80%938_MB_%E1%BA%A8n_%C2%B7_%3C90_MB_M%E1%BB%9F-10B981?style=for-the-badge" alt="2.0–8 MB RAM khay hệ thống · Dưới 90 MB khi mở" /></a>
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

| | **MotlySCL (`v1.7.6`)** | SoundCloud Web (Tab trình duyệt) | Ứng dụng Electron / WebView2 |
| :--- | :--- | :--- | :--- |
| **RAM (Thu nhỏ xuống Khay hệ thống)** | **2.0–8 MB** (`0%` CPU) | Tiến trình trình duyệt vẫn chạy nền | Runtime Chromium / WebView2 vẫn thường trực |
| **RAM (Khi mở cửa sổ / Phát nhạc)** | **Dưới 90 MB** (thường `35–85 MB`) | Nguyên tab trình duyệt + JS VM + media stack | Tiến trình trình duyệt nhúng + âm thanh |
| **Dung lượng tải xuống** | **10.58 MiB** (`.exe`) · **9.12 MiB** (AppImage) | Cần có trình duyệt | Bộ cài kèm runtime đầy đủ |
| **Dung lượng trên ổ đĩa** | **~10.58 MiB** (`.exe`) / **~9.12 MiB** (AppImage) | Bộ cài trình duyệt + cache | Runtime + tài nguyên web đóng gói |
| **Chạy nhân trình duyệt bên trong** | **Không** (Thuần Native Rust OpenGL) | Có | Có |

| Trạng thái | Ảnh chụp thực tế Windows Task Manager |
| :--- | :--- |
| **Ẩn xuống Khay hệ thống** (`2.0–8 MB` · ảnh chụp `5.2 MB` · `0%` CPU) | <img src="docs/ram-tray.png" alt="Mức RAM MotlySCL khi ẩn xuống khay hệ thống: 5.2 MB, 0% CPU" width="686" /> |
| **Đang phát nhạc** (ảnh chụp `35.2 MB` · `< 90 MB` khi mở cửa sổ) | <img src="docs/ram-playing.png" alt="Mức RAM MotlySCL khi đang phát nhạc: 35.2 MB (dưới 90 MB khi mở cửa sổ), 0% CPU" width="685" /> |

<sub><b>Ghi chú:</b> Ảnh đo RAM & CPU trên được chụp trực tiếp qua Windows Task Manager trên <b>Windows 11 Pro PC</b> (đo trên bản <code>v1.6.0</code>); xem <a href="https://github.com/motly-suana/MotlySCL/releases/tag/v1.7.6">Release v1.7.6</a> kèm tệp <code>SHA256SUMS.txt</code> cho cả bản Windows MSVC và Linux AppImage.</sub>

---

## Tổng quan

MotlySCL là ứng dụng nghe nhạc SoundCloud độc lập viết hoàn toàn bằng Native Rust (`winit` + `glutin` + `egui_glow`/`egui` OpenGL, `rodio`/`symphonia` và `rustls`). Ứng dụng loại bỏ hoàn toàn Electron, Chromium, WebView2 cũng như vòng lặp poll của `eframe` — giữ mức tiêu thụ RAM thấp, triệt tiêu quay vòng CPU khi ẩn xuống khay hệ thống và phát trực tiếp luồng nhạc chất lượng cao từ SoundCloud. Bản Windows x64 và Linux x86_64 AppImage hiện có; macOS vẫn nằm trong [lộ trình](#l%E1%BB%99-tr%C3%ACnh-ph%C3%A1t-tri%E1%BB%83n-t%E1%BB%9Bi-v20).

- **Đăng nhập phân theo trình duyệt & Motly Auth API mã nguồn mở:** Hỗ trợ **Đăng nhập 1-click qua trình duyệt (Browser Allow)** qua máy chủ OAuth 2.1 + PKCE mã nguồn mở ([`motlysuana.org`](https://motlysuana.org) · [mã nguồn Go](https://github.com/motly-suana/motly-auth-api)), **tự động nhập cookie Firefox / Zen / LibreWolf**, dán thông minh từ Cookie header / cURL / JSON, hoặc nhập trực tiếp `oauth_token` kết nối thẳng tới `api-v2.soundcloud.com` qua TLS (`rustls`). Không telemetry, không thu thập mật khẩu.
- **Chất lượng âm thanh & Hỗ trợ một phần Go+ (Không có Widevine/PlayReady CDM):** Phát đầy đủ nhạc SoundCloud thường (MP3, Ogg Opus thuần Rust, AAC, **AES-128-CBC `encrypted-hls`**) cùng các luồng **Go+ HQ không khóa DRM (`256kbps` / `160kbps AAC`)** khi tài khoản của bạn có Go+ và SoundCloud cấp luồng không CENC. Các bài Go+ của hãng đĩa lớn bị mã hóa **Widevine / PlayReady CENC DRM** không thể giải mã bằng app Rust thuần (do không nhúng nhân Chromium/WebView2 CDM), nên MotlySCL sẽ tự phát **bản nghe thử 30s chính chủ** kèm nhãn vàng **`PREVIEW 30S`** rõ ràng thay vì báo lỗi trắng.
- **Tua không khóa âm thanh & tự khôi phục WASAPI:** Tua trước khi nạp sink (`64 KB` cache đĩa + nhảy segment HLS `#EXTINF`, HTTP `206` Range, đồng bộ header Ogg Opus) loại bỏ triệt để tình trạng mất tiếng vĩnh viễn sau khi tua và tự động nối lại đầu ra âm thanh khi thiết bị gặp sự cố.
- **Hồ sơ Nghệ sĩ, Tìm kiếm Người dùng & Liquid Glass UI:** Bấm vào tên nghệ sĩ ở mọi danh sách bài hát, thanh phát, Now Playing hoặc Playlist để xem trang Profile đầy đủ (`Popular`, `Tracks`, `Playlists & Albums`, `Likes`, `Follow`), chuyển chế độ tìm kiếm `Tracks | Artists & Users` cùng các khối Liquid Glass bo góc (`20px`/`22px`) trên nền động 3 sắc độ trích xuất từ ảnh bìa và chuẩn hóa Unicode NFC tiếng Việt.
- **Zero-Spin System Tray & Thu hồi RAM khi ẩn:** Chạy thuần `ControlFlow::Wait`/`WaitUntil` với bộ điều khiển phát nhạc nền lo chuyển bài, phím Media (SMTC) và nút điều khiển System Tray; khi ẩn cửa sổ sẽ giải phóng texture GPU tạm, gỡ các bộ font CJK mở rộng khỏi RAM và gọi cắt working set Windows (`K32EmptyWorkingSet`) để CPU và RAM ở mức tối thiểu.
- **Nạp font CJK & Emoji theo nhu cầu (On-Demand):** Các gói font chữ tượng hình nặng trên Windows (~50 MB) chỉ được nạp khi danh sách phát, hồ sơ nghệ sĩ, bài hát hoặc lời nhạc có chứa ký tự tương ứng và tự giải phóng khi ẩn xuống khay hệ thống, giữ vững mức RAM phát nhạc siêu nhẹ của MotlySCL.
- **Công tắc Tối ưu Hiệu năng & Chế độ Siêu nhẹ (`Cài đặt -> Hiệu năng & Tính năng`):** Mọi tính năng và hiệu ứng mặc định đều **BẬT sẵn**, đồng thời người dùng máy yếu / cần RAM thấp có thể bấm **Bật Chế độ Siêu nhẹ** hoặc bật/tắt từng module độc lập (Hiệu ứng nền & Liquid Glass, Ảnh bìa: Toàn bộ / Chỉ bài đang phát / Tắt hết, Nạp font CJK, Trang Khám phá & Radio, Lời bài hát đồng bộ, DSP EQ/Tốc độ/Cao độ, Miniplayer nổi & Nhập Playlist). Cấu hình tắt được lưu vĩnh viễn vào `config.json` qua các lần khởi động lại, ẩn giao diện ngay lập tức và giải phóng texture GPU, font và bộ nhớ đệm (kèm Win32 `K32EmptyWorkingSet`).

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
| **Bộ phát âm thanh** | Streaming qua bộ đệm đĩa (`64 KB`), AAC 256kbps/160kbps (luồng không DRM; **hỗ trợ một phần Go+**: bài khóa Widevine/PlayReady CENC phát thử 30s kèm nhãn `PREVIEW 30S`), MP3, Ogg Opus thuần Rust, giải mã AES-128-CBC `encrypted-hls` & MPEG-TS PES, tua bất đồng bộ chống mất tiếng hoàn toàn, LRU cache ảnh bìa 28 mục, tự khôi phục thiết bị WASAPI |
| **DSP & Điều khiển** | Equalizer 10 dải (`31 Hz`–`16 kHz`) kèm Auto-Headroom, 8 preset mặc định + **preset tự tạo của người dùng** (lưu/đổi tên/xóa), chọn thiết bị đầu ra `cpal` kèm tự nối lại khi đổi thiết bị mặc định, chỉnh độc lập **Tốc độ (`0.50x`–`2.00x`) & Cao độ (`-12` đến `+12 bán cung`)** bằng OLA Hann-window, Shuffle, Lặp lại (Off / All / One) |
| **Khám phá, Thư viện & Lyrics** | Tab **Khám phá** (`Thịnh hành` / `Top 50` 11 thể loại, tải lười khi mở tab) & Playlist gợi ý, **Radio bài tương tự** (nối tiếp cuối hàng đợi, không xóa bài người dùng đã thêm), **Lời bài hát đồng bộ (`LRCLib`)** bấm để tua, **Nhập Playlist nền tảng khác** (Spotify, Apple Music, Deezer, Tidal, Amazon Music, Resso, CSV/text, hỗ trợ xóa playlist đã nhập), tìm kiếm Bài hát & Nghệ sĩ, **Hồ sơ Nghệ sĩ**, Likes & Queue |
| **Giao diện & Miniplayer** | Song ngữ (**English** / **Tiếng Việt**), 6 chủ đề (**Liquid Glass**, **OLED Đen sâu**, Midnight Navy, Nord Arctic, Rosé Pine, Flat Minimal), 10 màu nhấn, **Miniplayer nổi (`Ctrl+M`)**, tương thích cửa sổ hẹp `620×400` cho Player & Lyrics, phóng to/thu nhỏ UI (`Ctrl +/-/0`), nạp font CJK/Emoji theo nhu cầu, mật độ Compact/Cozy, kéo viền 8 hướng Win32 |
| **Hiệu năng & Chế độ Siêu nhẹ** | Toàn bộ tính năng mặc định **BẬT sẵn**; bộ công tắc lưu vĩnh viễn vào `config.json` (không tự bật lại khi mở app) + **Chế độ Siêu nhẹ 1-click**: tắt độc lập Hiệu ứng nền & Liquid Glass, Ảnh bìa (`Toàn bộ` / `Chỉ bài đang phát` / `Tắt hết`), font CJK, Khám phá/Radio, Lyrics, DSP EQ/Tốc độ/Cao độ và Miniplayer/Nhập Playlist, ẩn UI và thu hồi GPU/RAM ngay tức thì |
| **Tích hợp Windows & Linux** | System Tray không quay vòng (`ControlFlow::Wait`, Win32 `K32EmptyWorkingSet` + Linux `StatusNotifierItem`/`ksni`), ẩn khi bấm đóng, phím Media phần cứng (`SMTC` trên Windows / `MPRIS D-Bus` trên Linux), nhúng `Noto Sans` tiếng Việt cho Linux, mã hóa `Windows DPAPI` & Linux `Secret Service`, tự sao lưu `.json.bak` cho cấu hình |

---

## Hướng dẫn sử dụng nhanh

1. Tải tệp `motly-scl.exe` (Windows x64 MSVC) hoặc `MotlySCL-x86_64.AppImage` (Linux x86_64) tại trang [Releases](https://github.com/motly-suana/MotlySCL/releases/latest) và kiểm tra chéo với `SHA256SUMS.txt`.
2. Mở `motly-scl.exe` trên Windows, hoặc chạy `chmod +x MotlySCL-x86_64.AppImage && ./MotlySCL-x86_64.AppImage` trên Linux. Bạn có thể tìm kiếm và nghe ngay các bài hát công khai, hoặc đăng nhập để đồng bộ Liked Tracks, Playlists và nghe các luồng không DRM theo quyền tài khoản SoundCloud của bạn (**hỗ trợ một phần Go+**: bài Go+ không khóa CENC phát full 256kbps; bài khóa Widevine/PlayReady CENC phát thử 30s chính chủ kèm nhãn `PREVIEW 30S`).

Bản Linux AppImage hỗ trợ X11/Wayland, viền cửa sổ hệ thống thu phóng chuẩn, điều khiển media **MPRIS D-Bus**, khay **StatusNotifier (`ksni`)**, tự động mở lại âm thanh khi đổi thiết bị mặc định, và nhúng sẵn font `Noto Sans` để hiển thị tiếng Việt sắc nét. Trên phiên Wayland có XWayland, MotlySCL mặc định chạy XWayland để resize ổn định (đặt `MOTLY_FORCE_WAYLAND=1` nếu muốn ép dùng Wayland native). Token trên Linux được lưu qua **Secret Service** (GNOME Keyring / KWallet); nếu dịch vụ chưa bật, app vẫn lưu toàn bộ cài đặt bình thường và chỉ giữ phiên đăng nhập trong RAM.

### Đăng nhập (Phân theo trình duyệt & Motly Auth API)

Vào **Settings -> Account & General** (hoặc bấm **Sign in with SoundCloud** ở tab Likes/Playlists) và chọn đúng tab trình duyệt của bạn:

1. **Chrome / Edge / Brave & Mọi trình duyệt (Khuyên dùng):** Bấm **Sign in with SoundCloud (Browser Allow)** để xác thực qua máy chủ chính `https://motlysuana.org` (tự động chuyển sang máy chủ dự phòng khi cần, hoặc bấm **Use Backup Auth Server** để chọn thủ công).
2. **Firefox / Zen / LibreWolf / Floorp / Waterfox:** Bấm **Auto-Import Firefox / Zen Cookie** để đọc bản sao tạm an toàn lấy `oauth_token` trực tiếp mà không khóa trình duyệt.
3. **Nhập Token thủ công (`oauth_token` / Smart Paste qua F12):** Đăng nhập [soundcloud.com](https://soundcloud.com), nhấn `F12` -> **Application** (Chrome/Edge) hoặc **Storage** (Firefox) -> **Cookies**, sao chép `oauth_token` (hoặc dán nguyên chuỗi Cookie / cURL / JSON) rồi bấm **Sign In**.

Thông tin đăng nhập được lưu cục bộ tại `%APPDATA%\MotlySCL\MotlySCL\config\config.json` (hoặc ngay cạnh `motly-scl.exe` nếu bạn tạo sẵn tệp `config.json` cùng thư mục để dùng chế độ Portable).

---

## Quyền riêng tư & Bảo mật

MotlySCL được thiết kế để cộng đồng có thể kiểm chứng hoàn toàn cả mã nguồn ứng dụng desktop lẫn máy chủ OAuth đi kèm — xem chi tiết đầy đủ mô hình tin cậy, danh sách kết nối mạng và kênh báo cáo lỗ hổng mật tại **[Chính sách Bảo mật (`SECURITY.md`)](SECURITY.md)**:

- **Cơ chế hoạt động của `motlysuana.org` (Motly Auth API) — Mã nguồn mở 100%:**
  - Luồng SoundCloud OAuth 2.1 + PKCE yêu cầu `SC_CLIENT_SECRET` ở phía server để đổi authorization code và làm mới refresh token dùng một lần, nhằm tránh nhúng secret vào file `.exe`.
  - Toàn bộ mã nguồn gateway đã được công khai theo giấy phép GPL-3.0 tại [`motly-suana/motly-auth-api`](https://github.com/motly-suana/motly-auth-api) (viết thuần thư viện chuẩn Go `net/http`, không framework ngoài).
  - **Không ghi log token/query & chính sách header chặt:** Gateway không ghi access token, refresh token hay query string (chứa `code`/`state` OAuth) vào log; trả header `Cache-Control: no-store` và `Referrer-Policy: no-referrer`; chặn SSRF bằng allowlist tên miền SoundCloud; và `GET /tracks/{urn}/stream` trả HTTP `302` chuyển hướng thẳng về CDN của SoundCloud nên luồng âm thanh không đi qua `motlysuana.org`.
  - **Mã hóa phiên & thu hồi tức thì:** Token phục vụ làm mới phiên được mã hóa lưu trữ bằng **AES-256-GCM**, gắn với `session_id` ngẫu nhiên (khóa cứng theo host `motlysuana.org`, không gửi nhầm sang máy chủ dự phòng) và bị xóa ngay phía server qua `POST /auth/logout` khi bạn đăng xuất. Bạn cũng có thể tự host `motly-auth-api` bằng Docker hoặc Fly.io.
- **Chế độ không qua máy chủ trung gian (Kết nối thẳng SoundCloud):** Nếu bạn muốn hoàn toàn không đi qua Auth API, hãy dùng **Auto-Import Firefox / Zen** hoặc dán thẳng `oauth_token` (`F12` / Smart Paste). Lúc này MotlySCL chỉ giao tiếp trực tiếp với `soundcloud.com`, `api-v2.soundcloud.com` và CDN của SoundCloud qua TLS (`rustls`).
- **Minh bạch kết nối mạng:** MotlySCL **không chứa telemetry, không gửi báo cáo lỗi ngầm, không tự động cập nhật nền và không tải công cụ media bên ngoài**. Luồng âm thanh chỉ kết nối tới hệ thống chính thức của SoundCloud (cùng cổng OAuth bạn chọn nếu dùng đăng nhập 1-click Browser Allow); tính năng **Lời bài hát (`https://lrclib.net`)** và **Nhập Playlist** (chỉ gọi HTTPS tới danh sách host Spotify/Apple/Deezer/Tidal/Amazon/Resso cho phép, kiểm tra redirect từng chặng, timeout 15s, giới hạn 2 MiB) chạy qua HTTP client tách biệt hoàn toàn không gửi kèm `Origin`/`Referer`/token SoundCloud và chỉ kích hoạt khi người dùng sử dụng. Xem chi tiết tại [`SECURITY.md`](SECURITY.md#3-complete-outbound-network-inventory).
- **Mã hóa token cục bộ (`Windows DPAPI`):** Trên Windows, `oauth_token` và `oauth_session_id` trong `config.json` được tự động mã hóa khi lưu trữ bằng **Windows DPAPI** (`CryptProtectData` với cờ `CRYPTPROTECT_UI_FORBIDDEN`, định dạng `dpapi:v1:`) gắn chặt với tài khoản người dùng Windows hiện tại.

---

## Lộ trình phát triển tới v2.0

Tham khảo các chuẩn tính năng từ [`ytm-rs`](https://github.com/grapedjuice/ytm-rs) và [`soundcloud_mod`](https://github.com/LazerProOk1/soundcloud_mod) để mở rộng hệ sinh thái thuần Rust:

### `v1.7` — Bảo mật cục bộ, Linux AppImage, Discord RPC & Mini Player
- [x] **Mã hóa Windows DPAPI & Linux Secret Service (`v1.7.0`–`v1.7.5`):** Tự động mã hóa `oauth_token` và `oauth_session_id` bằng **Windows DPAPI** (`CryptProtectData`) trên Windows và **Secret Service** (`org.motlysuana.MotlySCL`) trên Linux, kèm sao chép cookie tạm `O_EXCL`/`0o600`, khóa host chặt, build native Windows MSVC, `PREVIEW 30S` và custom EQ presets.
- [x] **Bản Linux x86_64 AppImage (`v1.7.5`):** Chạy thuần X11 / Wayland (`egui`/`winit`/`glutin`/`cpal`), điều khiển media **MPRIS D-Bus**, khay **`ksni` StatusNotifierItem**, tự chuyển đổi thiết bị âm thanh mặc định và nhúng sẵn Noto Sans.
- [ ] **Discord Rich Presence & Last.fm / ListenBrainz Scrobbling:** Hiển thị bài đang nghe, ảnh bìa và thời gian thực lên Discord cùng hỗ trợ scrobble tùy chọn.
- [ ] **Chế độ Mini Player & Tùy biến phím tắt toàn cục:** [x] Đã có Miniplayer thu gọn nổi trên màn hình (`Ctrl+M`); [ ] phần gán lại phím tắt toàn cục trong Settings đang phát triển tiếp.

### `v1.8` — Mở rộng gói cài đặt, macOS & Opt-in Updater
- [ ] **Gói `.deb` / `.rpm` cho Linux:** Đóng gói cài đặt distro song song với bản `x86_64.AppImage` hiện có.
- [ ] **Bản macOS (`.app` Universal):** Hỗ trợ thanh menu, macOS Keychain và phím media chuẩn `MPNowPlayingInfoCenter`.
- [ ] **Thông báo cập nhật tùy chọn (Opt-in):** Kiểm tra phiên bản mới từ GitHub Releases ngay trong mục About khi người dùng bật.

### `v1.9` — Trình phát nâng cao, Lưu Offline & Lời bài hát
- [ ] **Gapless Playback, Crossfade & Chuẩn hóa âm lượng:** Nạp trước bài kế tiếp phát liền mạch không ngắt quãng, chuyển bài mượt crossfade, cân bằng âm lượng ReplayGain / EBU R128, lặp đoạn A-B và hẹn giờ tắt (Sleep Timer).
- [ ] **Chỉnh sửa Playlist, Kéo thả Queue & Nghe Offline:** Kéo thả sắp xếp hàng đợi/playlist, ghim playlist ra sidebar, đổi ảnh bìa playlist và tải/đồng bộ Likes & Playlists nghe ngoại tuyến.
- [ ] **Lời bài hát đồng bộ (`LRCLib`) & Visualizer âm thanh:** [x] Đã có lyric đồng bộ thời gian thực `LRCLib` ở Now Playing; [ ] thanh phổ tần số GPU nhẹ đang phát triển tiếp.

### `v2.0` — Khám phá âm nhạc, Theme Engine & Hệ sinh thái mở
- [x] **Trang Khám phá cá nhân hóa & Radio vô tận:** Bảng xếp hạng 11 thể loại (`Thịnh hành` / `Top 50`), playlist gợi ý (`/mixed-selections`) và Radio bài tương tự (`/tracks/{id}/related`).
- [ ] **Nhập thư viện từ nền tảng khác & Bộ chỉnh Theme tự do:** [x] Đã có bộ nhập playlist Spotify/Apple/Deezer/Tidal/Amazon/Resso/CSV cùng 6 bộ Theme (gồm `OLED Đen sâu`); [ ] tùy biến `theme.conf` & kính Mica/Acrylic Windows 11 đang phát triển tiếp.
- [ ] **Tự cập nhật tùy chọn & Đa ngôn ngữ cộng đồng:** Cập nhật trực tiếp trong app (Windows Portable / Linux AppImage) và mở rộng thêm các ngôn ngữ mới ngoài Tiếng Anh & Tiếng Việt.

---

## Phím tắt

| Phím tắt | Chức năng |
| :--- | :--- |
| `Space` | Phát / Tạm dừng |
| `Ctrl + M` | Bật / tắt Miniplayer nổi |
| `Ctrl + Mũi tên phải` | Bài tiếp theo |
| `Ctrl + Mũi tên trái` | Bài trước (hoặc phát lại từ đầu nếu quá 3 giây) |
| `Ctrl + F` | Trỏ nhanh vào thanh tìm kiếm |
| `Ctrl + +` / `-` / `0` | Phóng to / Thu nhỏ / Đặt lại tỷ lệ giao diện |
| `Esc` | Đóng màn hình Now Playing / Thoát Miniplayer |
| Phím Media phần cứng | Phát, Tạm dừng, Bài sau, Bài trước, Tua (hoạt động cả khi ẩn xuống khay hệ thống) |

---

## Biên dịch từ mã nguồn

MotlySCL sử dụng hoàn toàn các thư viện thuần Rust (`rustls-tls`, không phụ thuộc OpenSSL/native-tls), đính kèm `desktop/Cargo.lock` để đảm bảo tái lập bản dựng (`--locked`), hỗ trợ biên dịch trực tiếp trên Windows MSVC hoặc cross-compile từ Linux.

### Biên dịch trực tiếp trên Windows (MSVC — Bản phát hành chính thức)

Yêu cầu cài sẵn toolchain Rust MSVC và Windows SDK (`rc.exe`, đi kèm Visual Studio Build Tools C++):

```powershell
cd desktop
cargo test --locked
cargo build --release --locked
```

Tệp thực thi đầu ra: `desktop/target/release/motly-scl.exe`

### Biên dịch trực tiếp trên Linux

```bash
sudo apt-get install -y pkg-config libasound2-dev libdbus-1-dev
cd desktop
cargo test --locked
cargo build --release --locked
```

Tệp thực thi đầu ra: `desktop/target/release/motly-scl`

### Cross-compile tệp `.exe` cho Windows từ Linux

```bash
sudo apt-get install -y mingw-w64
rustup target add x86_64-pc-windows-gnu

cd desktop
cargo test --locked
cargo build --release --locked --target x86_64-pc-windows-gnu
```

Tệp thực thi đầu ra: `desktop/target/x86_64-pc-windows-gnu/release/motly-scl.exe`

---

## Người đóng góp (Contributors)

Cảm ơn cộng đồng đã chung tay tối ưu hiệu năng Native Rust và mở rộng hệ sinh thái đa nền tảng cho MotlySCL:

- **[Motlysuana (`@motly-suana`)](https://github.com/motly-suana)** — Tác giả & Duy trì chính (Engine OpenGL, luồng decode/tua HLS, Windows DPAPI, `motly-auth-api`)
- **[minh.sys (`@bnhminh1010`)](https://github.com/bnhminh1010)** — Cổng Linux `x86_64` AppImage, MPRIS D-Bus, khay `ksni`, Secret Service, preset EQ tự tạo & xử lý 20 lỗi audio/bảo mật ([#1](https://github.com/motly-suana/MotlySCL/pull/1))
- **[Bui Huy Hoang (`@dusk2608-cyber`)](https://github.com/dusk2608-cyber)** — Khám phá & Radio, 6 Theme (gồm OLED Đen sâu), Speed/Pitch DSP, Lời bài hát đồng bộ LRCLib, Miniplayer nổi, Nhập Playlist & resize cửa sổ Win32 ([#2](https://github.com/motly-suana/MotlySCL/pull/2))

---

## Miễn trừ trách nhiệm & Nhãn hiệu

**MotlySCL** (cùng cổng xác thực tùy chọn [`motly-auth-api`](https://github.com/motly-suana/motly-auth-api) / `motlysuana.org`) là **dự án mã nguồn mở độc lập, không chính thức**. Dự án **không liên kết, không trực thuộc, không được tài trợ, chứng thực hay bảo trợ bởi SoundCloud Global Limited & Co. KG** ("SoundCloud").

Mọi nhãn hiệu, logo, tên thương mại và tên sản phẩm — bao gồm **SoundCloud** và **SoundCloud Go+** — đều thuộc quyền sở hữu của các chủ sở hữu tương ứng và chỉ được dùng để chỉ định khả năng tương thích dịch vụ. MotlySCL chỉ truy cập các luồng âm thanh, bản nghe thử chính thức và tính năng tài khoản mà hệ thống SoundCloud cho phép đối với phiên hiện tại; người dùng tự chịu trách nhiệm tuân thủ Điều khoản Sử dụng của SoundCloud.

---

## Giấy phép

MotlySCL (`Copyright (C) 2026 Motlysuana`) được phát hành theo **[Giấy phép Công cộng GNU phiên bản 3 (GPLv3)](LICENSE)**.

Phần logic API SoundCloud nền tảng, xác thực và thiết kế kế thừa từ [`LazerProOk1/soundcloud_mod`](https://github.com/LazerProOk1/soundcloud_mod) cùng toàn bộ thông báo bản quyền và giấy phép của các crate Rust mã nguồn mở đóng gói kèm (`egui`, `winit`, `rodio`, `symphonia`, `rustls`, `reqwest`, `tokio`, v.v.) được tổng hợp đầy đủ tại **[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)** (tạo qua `cargo-about`). Để xem chính sách bảo mật và kênh báo cáo lỗ hổng riêng tư, hãy xem **[Chính sách Bảo mật (`SECURITY.md`)](SECURITY.md)**.
