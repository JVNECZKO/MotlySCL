# Privacy Policy

[English](#english) · [Tiếng Việt](#tiếng-việt) · [Terms of Use](TERMS.md) · [Security Policy](SECURITY.md) · [Website (`motlysuana.org/privacy`)](https://motlysuana.org/privacy)

**Last Updated:** December 6, 2026  
**Project:** MotlySCL (Desktop App) & Motly Auth API (`motlysuana.org`)  
**Maintainer:** Motlysuana (Open Source, GPL-3.0)

MotlySCL is an independent open-source desktop SoundCloud client. We built MotlySCL and its optional OAuth gateway (`motly-auth-api`) around data minimization: **zero analytics, zero telemetry, zero ads, and full source-code transparency**.

---

<a id="english"></a>
## 1. Summary — What We Never Collect

- **No telemetry, analytics, or crash uploaders:** MotlySCL never phones home with usage metrics, listening habits, search history, hardware fingerprints, or crash dumps.
- **No ad trackers or tracking cookies:** Neither the desktop app nor [`motlysuana.org`](https://motlysuana.org) sets advertising or behavioral cookies. (`motlysuana.org` only stores your `EN` / `VI` language preference in browser `localStorage` under `motly_lang` when toggled.)
- **No password collection:** Authentication happens via your browser directly with SoundCloud (OAuth 2.1 + PKCE) or using a session token you supply locally.
- **No audio proxying:** When streaming via `motlysuana.org`, audio bytes never pass through `motlysuana.org` — `/tracks/{urn}/stream` responds with an HTTP `302 Found` directly to SoundCloud's official CDN.

## 2. Information Processed by Feature

Because software cannot work without network requests, below is the exact data processed only when you use each feature:

### A. SoundCloud Playback & Library Access
- **Direct Mode (`oauth_token`, Firefox/Zen cookie import, or Guest mode):** Requests go directly from your PC over pure-Rust TLS (`rustls`) to SoundCloud (`soundcloud.com`, `api-v2.soundcloud.com`, and official SoundCloud CDNs). No `motlysuana.org` gateway server is contacted.
- **1-Click Browser OAuth Mode (`motlysuana.org` or self-hosted `motly-auth-api`):**
  - During sign-in, the gateway creates a temporary PKCE login request (`code_verifier`, `state`) expiring in `LOGIN_TTL_MINUTES` (default `10` minutes).
  - Once you click **Allow** on SoundCloud, the gateway stores your SoundCloud OAuth `access_token` and single-use `refresh_token` encrypted at rest using **AES-256-GCM** inside `/data/sessions.enc` (and optionally encrypted inside Upstash Redis over HTTPS when the server operator sets `UPSTASH_REDIS_REST_URL`), bound to an opaque random `session_id` sent only back to `motlysuana.org` (`resolve_session_hosts`).
  - If `motlysuana.org` is unreachable when starting a new login (or if you manually select **Use Backup Auth Server**), the app may try fallback gateway hosts (`api.scdinternal.site` or `api.scnative.space`), which are external third-party hosts not covered by the `motlysuana.org` instance store; active `motlysuana.org` sessions remain strictly pinned to `motlysuana.org` and are never forwarded to backup hosts.

### B. Server Logs & Rate Limiting (`motlysuana.org`)
- **Access logs (`internal/httpapi/middleware.go`):** Logs record **only** the HTTP method, URL path, status code, and latency in milliseconds. **OAuth tokens, `x-session-id` headers, and URL query strings (which carry OAuth `code` / `state`) are never written to logs.**
- **Rate limiters:** Client IP addresses are processed ephemerally in server memory strictly to prevent abuse and DDoS bursts (`/auth/login`, `/auth/login/status`), not stored as permanent user profiles.

### C. Local Data Stored on Your Computer
Everything below stays strictly on your own machine inside your config/cache directory (`%APPDATA%\MotlySCL\MotlySCL\` on Windows, `~/.config/MotlySCL/` or `~/.cache/MotlySCL/` on Linux, `~/Library/Application Support/org.motlysuana.MotlySCL/` or `~/Library/Caches/org.motlysuana.MotlySCL/` on macOS, or next to the binary in portable mode):
- **Protected Credentials (`desktop/src/platform/secrets.rs`):**
  - On **Windows**, `oauth_token`, `oauth_session_id`, `lastfm_session_key`, and `listenbrainz_token` in `config.json` are encrypted using **Windows DPAPI** (`CryptProtectData`, tied to your Windows user account).
  - On **Linux**, credentials are stored in your desktop **Secret Service** (GNOME Keyring / KWallet under `org.motlysuana.MotlySCL`). If no Secret Service is available, MotlySCL keeps the tokens/secrets strictly in RAM for the active session rather than saving plaintext to disk.
  - On **macOS**, credentials persisted in `config.json` are sealed with **ChaCha20-Poly1305** (`ring`, `local:v1:` format) using a 32-byte key stored in `secrets.key` (`0o600`) beside `config.json` and generated from the OS CSPRNG on first use, with temporary key/plaintext buffers volatile-zeroized in RAM. The macOS login Keychain is deliberately skipped so ad-hoc signed builds never prompt with repeated authorization dialogs.
- **Playback History & Cache:** Recent track history (`recent_history.json`, capped at the last 50 tracks), settings (`config.json`), non-DRM audio cache (LRU size cap, default `250 MB`; 30-second CENC DRM previews are never cached permanently), and local crash diagnostics (`crash.log`).

### D. Optional User-Triggered Integrations (Zero SoundCloud Auth Sent)
- **Firefox / Zen / LibreWolf Cookie Import:** Strictly on explicit button click, copies `cookies.sqlite` to a temporary `O_EXCL` (`0o600`) file locally, extracts only SoundCloud `oauth_token`, and deletes the temp copy immediately. Browser history and other sites are never inspected or uploaded.
- **Synced Lyrics (`https://lrclib.net`):** Triggered only when viewing Lyrics; sends track title, artist, and duration (never your account token or SoundCloud headers).
- **Playlist Importer:** Triggered only when pasting a URL from allowlisted services (`open.spotify.com`, `api.deezer.com`, `deezer.com`, `music.apple.com`, `tidal.com`, `music.amazon.*`, `resso.com` / `resso.app`), capped at 2 MiB and 5 validated HTTPS redirects, with zero SoundCloud credentials sent.
- **Wi-Fi Speakers (Google Cast & DLNA/UPnP):** Runs local LAN `mDNS`/`SSDP` discovery only when opened; connects only to verified RFC1918 private LAN IPs via an ephemeral HTTP audio relay protected by a 128-bit random token. Zero SoundCloud tokens are sent to speakers.
- **Discord Rich Presence (`desktop/src/presence/discord.rs`):** Toggleable (enabled by default; holds zero sockets/tasks when idle or disabled); communicates only over Discord's local IPC socket/named pipe using App ID `1579086432742678710` (or user-configured custom ID) and passes the SoundCloud artwork HTTPS URL (or `motlyscl_logo` fallback), track title, artist, timestamps, and links locally to the Discord client on your PC (respecting **Artwork Mode: Off**). Runs zero sockets/tasks when disabled.
- **Last.fm & ListenBrainz Scrobbling (`desktop/src/presence/scrobble.rs`):** Opt-in only; skips tracks shorter than 30s and all 30s DRM previews, submitting at `min(50% duration, 240s)`. Last.fm uses stateless `/lastfm/{login,callback,login/status,now-playing,scrobble}` endpoints on `motlysuana.org` — your `lastfm_session_key` is encrypted and stored **only on your local PC** (never saved to server `sessions.enc` or Redis) and wiped immediately when clicking **Disconnect**. ListenBrainz submits directly to `https://api.listenbrainz.org` over HTTPS using your encrypted local token. Zero SoundCloud auth headers are ever sent to Discord, Last.fm, or ListenBrainz.
- **One-Shot Update Check:** Sends at most a single 0-byte `HEAD` request to GitHub Releases (`github.com/motly-suana/MotlySCL/releases/latest`) on startup (disableable in **Settings → About**) or manual click; never downloads executables automatically.

## 3. Data Retention, Deletion & Your Choices

- **Instant Server-Side Deletion (`POST /auth/logout`):** Clicking **Sign Out** in MotlySCL deletes your session and encrypted OAuth tokens immediately from `motlysuana.org` (disk + Redis if enabled) and wipes your local Secret Service entry / config tokens (including `.bak`).
- **Inactive Session Expiry:** Server sessions expire automatically after `SESSION_TTL_DAYS` of inactivity (`3650` days default on `motlysuana.org`).
- **Upstream Revocation:** You can also revoke third-party app authorization at any time directly inside your [SoundCloud Connected Apps Settings](https://soundcloud.com/settings/connections).
- **Self-Hosting & Zero-Gateway Mode:** You may self-host [`motly-auth-api`](https://github.com/motly-suana/motly-auth-api) on your own hardware or use MotlySCL without any gateway via direct token / guest mode.

## 4. Children's Privacy

MotlySCL and `motlysuana.org` are not directed at children under the minimum age required to hold a SoundCloud account under applicable law (including GDPR/COPPA) and do not knowingly collect personal profiles for advertising.

## 5. Security & Contact

For full trust boundaries and release checksum verification, see [`SECURITY.md`](SECURITY.md). To privately report a security or privacy issue, submit a confidential report via **[GitHub Private Security Advisories](https://github.com/motly-suana/MotlySCL/security/advisories/new)**.

---

<a id="tiếng-việt"></a>
## Tóm tắt Tiếng Việt (Chính sách Quyền riêng tư)

**MotlySCL** và cổng đăng nhập mở **Motly Auth API (`motlysuana.org`)** là phần mềm mã nguồn mở độc lập theo giấy phép GPL-3.0, vận hành theo nguyên tắc **thu thập dữ liệu tối thiểu**:

1. **Không Telemetry, Không Quảng cáo, Không Cookie theo dõi:**
   - Ứng dụng desktop không gắn SDK phân tích hành vi, không tự gửi báo cáo lỗi (`crash.log` và tối đa 50 bài lịch sử `recent_history.json` chỉ nằm cục bộ trên máy bạn).
   - Trang web `motlysuana.org` không đặt cookie quảng cáo/theo dõi (chỉ lưu lựa chọn ngôn ngữ `EN`/`VI` tại `localStorage` trình duyệt khi bạn bấm đổi ngôn ngữ).
2. **Dữ liệu xử lý khi bạn sử dụng từng tính năng:**
   - **Nghe nhạc & Đăng nhập 1-Click OAuth (`motlysuana.org`):** Trong lúc đăng nhập trên trình duyệt, server tạo mã PKCE tạm thời (tự hết hạn mặc định sau 10 phút). Sau khi bạn bấm *Allow* trên SoundCloud, server chỉ lưu `access_token` và `refresh_token` được **mã hóa AES-256-GCM** (trong file `/data/sessions.enc`, và tùy chọn Upstash Redis mã hóa nếu người vận hành cấu hình) gắn với `session_id` ngẫu nhiên (tối đa `SESSION_TTL_DAYS = 3650` ngày nếu không đăng xuất). Âm thanh **không** đi qua `motlysuana.org` — mọi yêu cầu phát trả HTTP `302` trực tiếp tới CDN SoundCloud.
   - **Không ghi log nhạy cảm:** Nhật ký truy cập trên `motlysuana.org` chỉ ghi phương thức HTTP, đường dẫn, mã trạng thái và độ trễ; **tuyệt đối không ghi token, `x-session-id` hay query string (`code`/`state`)**. Giới hạn tốc độ (rate-limit) IP chỉ giữ tạm trong RAM để chống spam/DDoS.
   - **Bảo vệ token trên máy bạn:** Windows mã hóa bằng **Windows DPAPI**; Linux lưu vào **Secret Service** (`GNOME Keyring` / `KWallet`) và không bao giờ lưu plaintext ra ổ đĩa nếu dịch vụ chưa bật; macOS mã hóa **ChaCha20-Poly1305** (`ring`, định dạng `local:v1:`) bằng khóa 32-byte trong `secrets.key` (`0o600`, cạnh `config.json`, xóa vùng nhớ nhạy cảm sau khi dùng và không kích hoạt hộp thoại Keychain lặp lại trên bản ký ad-hoc). Áp dụng đồng bộ cho cả `oauth_token`, `oauth_session_id`, `lastfm_session_key` và `listenbrainz_token`.
   - **Các tính năng tùy chọn & bật/tắt độc lập:** Lời bài hát (`lrclib.net`), Nhập Playlist (Spotify/Apple/Deezer/Tidal/Amazon/Resso), Loa Wi-Fi LAN (Google Cast/DLNA qua IP nội bộ RFC1918), Đọc cookie Firefox/Zen cục bộ (tạo bản sao `0o600` đọc mỗi `oauth_token` rồi xóa ngay), **Discord Rich Presence** (bật mặc định nhưng tắt được bất kỳ lúc nào; IPC cục bộ, gửi URL bìa khi bật Ảnh bìa, 0 socket/tác vụ khi rảnh hoặc tắt), **Last.fm & ListenBrainz Scrobbling** (chỉ hoạt động khi bạn tự liên kết tài khoản; bỏ qua preview 30s; Last.fm đi qua endpoint phi trạng thái `/lastfm/*` không lưu `lastfm_session_key` lên server; ListenBrainz gửi thẳng `api.listenbrainz.org`), và Kiểm tra cập nhật 1 lần (1 request `HEAD` 0-byte tới GitHub, tắt được trong Settings). Tất cả đều không gửi token SoundCloud ra ngoài hệ thống SoundCloud.
3. **Quyền kiểm soát & Xóa dữ liệu của bạn:**
   - Bấm **Sign Out** sẽ gọi `POST /auth/logout` xóa ngay phiên và token trên `motlysuana.org`, đồng thời xóa token cục bộ và Secret Service trên máy.
   - Bạn có thể thu hồi quyền ứng dụng bất kỳ lúc nào tại [Cài đặt Kết nối SoundCloud](https://soundcloud.com/settings/connections), xóa thư mục cấu hình/cache trên máy, dùng chế độ kết nối thẳng không qua gateway, hoặc tự host `motly-auth-api`.
4. **Liên hệ bảo mật & quyền riêng tư:** Báo cáo lỗ hổng mật qua **[GitHub Private Security Advisories](https://github.com/motly-suana/MotlySCL/security/advisories/new)** (chi tiết tại [`SECURITY.md`](SECURITY.md)).
