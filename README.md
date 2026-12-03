<div align="center">

<img src="desktop/assets/icon.png" alt="MotlySCL" width="84" height="84" />

# MotlySCL

**Ultra-lightweight pure Native Rust SoundCloud client for Windows with SoundCloud Go+ HQ support.**

[English](README.md) · [Tiếng Việt](README.vi.md) · [Download Release](https://github.com/motly-suana/MotlySCL/releases/latest)

</div>

---

<p align="center">
  <img src="docs/preview-library.png" alt="MotlySCL Library View" width="100%" />
</p>

## Overview

MotlySCL is a standalone desktop SoundCloud player written entirely in native Rust using `winit`, `glutin`, `egui_glow`/`egui` (OpenGL), `rodio`/`symphonia`, and `rustls`. It contains no Electron runtime, no Chromium, no WebView2 process, and no `eframe` poll loop — delivering ultra-low memory overhead, zero UI redraw spin while minimized to the system tray, and direct high-bitrate streaming from SoundCloud.

- **Browser-Guided Authentication & Primary Motly Auth API:** Supports **1-click Browser OAuth Allow sign-in** via Motly's own OAuth 2.1 + PKCE gateway ([`motlysuana.org`](https://motlysuana.org), with automatic & manual backup server fallback), automatic **Firefox / Zen / LibreWolf cookie import**, smart Cookie/cURL/JSON token paste, or direct `oauth_token` entry connecting to `api-v2.soundcloud.com` over TLS (`rustls`). Zero telemetry or password collection.
- **Full SoundCloud Go+ HQ & Encrypted HLS + DRM Fallback:** Negotiates Go+ AAC 256kbps/160kbps, MP3, pure-Rust Ogg Opus, **AES-128-CBC `encrypted-hls`** streams, `#EXT-X-STREAM-INF` master playlists, and MPEG-TS PES audio streams — with automatic Go+ DRM fallback resolution when tracks use Widevine/PlayReady CENC.
- **Zero-Deadlock Instant Seek & Resilient Audio Recovery:** Pre-append decoder seeking (`64 KB` disk cache buffers + non-blocking `#EXTINF` HLS segment jumps, HTTP `206` Range offsets, and Ogg page re-sync) completely eliminates audio deadlocks and permanent mute states across seeks and device switches.
- **Artist Profiles, User Search & Liquid Glass UI:** Click any artist name across track rows, bottom player bar, Now Playing, or playlists to inspect their full Creator Profile (`Popular`, `Tracks`, `Playlists & Albums`, `Likes`, `Follow`), toggle `Tracks | Artists & Users` search, and enjoy frameless floating glass islands (`20px`/`22px` radii) over an animated 3-color cover-extracted backdrop with Unicode NFC support.
- **Zero-Spin System Tray & Working-Set Trim:** Driven strictly by `ControlFlow::Wait`/`WaitUntil` with a dedicated headless background playback controller for auto-advance, global Windows Media Keys (SMTC), and tray controls. Minimizing to the tray parks the UI event loop completely, releases transient GPU artwork/backdrop/icon textures, and trims the Windows working set (`K32EmptyWorkingSet`).

---

## Interface Previews

### Immersive Now Playing

Animated slide-up Liquid Glass stage over a moving 3-color cover-extracted backdrop with shadowed artwork, stream quality badge, and an integrated Up Next queue panel.

<p align="center">
  <img src="docs/preview-nowplaying.png" alt="MotlySCL Now Playing" width="100%" />
</p>

### Artist & Creator Profiles

Clickable artist links across the Library, Search, Player Bar, and Now Playing open a full Liquid Glass Artist Profile with verified status, follower stats, Follow toggle, `Popular` / `Tracks` / `Playlists & Albums` / `Likes` sub-tabs, and inline album detail navigation.

<p align="center">
  <img src="docs/preview-profile.png" alt="MotlySCL Artist Profile" width="100%" />
</p>

### 10-Band Graphic Equalizer & Settings

Real-time RBJ biquad filter bank with live frequency-response graph, click-free gain gliding, automatic anti-clipping headroom, 8 built-in presets, live audio output device switching, playback speed (`0.50x` to `2.00x`), backdrop/accent controls, and disk cache management.

<p align="center">
  <img src="docs/preview-equalizer.png" alt="MotlySCL 10-Band Graphic Equalizer" width="100%" />
</p>

---

## Features

| Category | Capabilities |
| :--- | :--- |
| **Audio Engine** | Streaming disk cache (`64 KB` I/O buffers), SoundCloud Go+ 256kbps/160kbps AAC, MP3, pure-Rust Ogg Opus, pure-Rust AES-128-CBC `encrypted-hls`, MPEG-TS PES audio extraction, Go+ CENC DRM fallback, lock-free pre-append async seek, bounded 28-entry LRU artwork cache, resilient WASAPI recovery |
| **DSP & Controls** | 10-band graphic equalizer (`31 Hz`–`16 kHz`) with Auto-Headroom anti-clip and 8 presets, live `cpal` output device switcher, playback speed (`0.50x`–`2.00x`), Shuffle, Repeat Off/All/One |
| **Library, Search & Profiles** | Track & **Artists / Users** search with pagination, full **Artist Profile** view (`Popular`, `Tracks`, `Playlists & Albums`, `Likes`, Follow toggle), Liked Tracks with instant filter and Like/Unlike sync, Playlists grid and shared detail hero, editable playback Queue |
| **Appearance & Language** | Bilingual interface (**English** default / **Tiếng Việt** live switcher), Liquid Glass floating islands (`20px`/`22px` radii, specular rims, smooth transitions), animated 3-color drifting cover backdrop (`Live Backdrop`), Static Cover Blur, Ambient Glow, Solid Dark, brightness slider, Dynamic cover-extracted or fixed accent colors, Compact/Cozy row density, frameless titlebar |
| **Windows Integration** | Zero-spin System Tray (`ControlFlow::Wait`, GPU texture release & working-set trim on hide) with minimize-on-close, global hardware Media Keys & Windows SMTC overlay, custom embedded `.exe` icon, portable `config.json` mode, automatic `crash.log` diagnostics |

---

## Quick Start

1. Download `motly-scl.exe` from the [Latest Release](https://github.com/motly-suana/MotlySCL/releases/latest) (single portable Windows x64 executable, no installer required).
2. Run `motly-scl.exe`. You can search and play public tracks immediately, or sign in to access your Liked Tracks, Playlists, and SoundCloud Go+ HQ streams.

### Signing In (Browser-Guided Login & Motly Auth API)

Open **Settings -> Account & General** (or click **Sign in with SoundCloud** from Liked Tracks / Playlists) and pick the tab matching your browser:

1. **Chrome / Edge / Brave & All Browsers (Recommended):** Click **Sign in with SoundCloud (Browser Allow)** to authorize via Motly's primary OAuth 2.1 + PKCE gateway (`https://motlysuana.org`, with automatic fallback — or click **Use Backup Auth Server** manually if needed).
2. **Firefox / Zen / LibreWolf / Floorp / Waterfox:** Click **Auto-Import Firefox / Zen Cookie** to safely copy and read your active `oauth_token` without locking the browser.
3. **Manual Token (`oauth_token` / Smart Paste via F12):** Log in at [soundcloud.com](https://soundcloud.com), press `F12` -> **Application** (Chrome/Edge) or **Storage** (Firefox) -> **Cookies**, copy `oauth_token` (or paste any Cookie header / cURL / JSON snippet), and click **Sign In**.

Your credentials are saved locally in `%APPDATA%\MotlySCL\MotlySCL\config\config.json` (or beside `motly-scl.exe` if you create an empty `config.json` next to the binary for portable mode).

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Space` | Play / Pause |
| `Ctrl + Right` | Next track |
| `Ctrl + Left` | Previous track (or restart if past 3s) |
| `Ctrl + F` | Focus search bar |
| `Esc` | Close Now Playing overlay |
| Hardware Media Keys | Play, Pause, Next, Previous, Seek (works while minimized to tray) |

---

## Building from Source

MotlySCL uses pure-Rust crates (`rustls-tls`, zero OpenSSL/native-tls dependencies) and supports both native Windows builds and Linux-to-Windows cross-compilation.

### Cross-Compile Windows `.exe` from Linux

```bash
sudo apt-get install -y mingw-w64
rustup target add x86_64-pc-windows-gnu

cd desktop
cargo test
cargo build --release --target x86_64-pc-windows-gnu
```

Output binary: `desktop/target/x86_64-pc-windows-gnu/release/motly-scl.exe`

---

## License

Released under the [MIT License](LICENSE).

Core API & auth logic adapted from LazerProOk1/soundcloud_mod (MIT License).
