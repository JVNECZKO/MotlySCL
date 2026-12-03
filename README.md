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

- **100% Open Source and Direct:** Connects directly to `api-v2.soundcloud.com` over TLS (`rustls`) via a shared HTTP client pool. No relay servers, no telemetry, no account credentials sent anywhere else.
- **SoundCloud Go+ HQ & Instant Async Seek:** Preserves full Go+ stream negotiation (HLS fMP4 AAC 256kbps/160kbps, MP3, and pure-Rust Ogg Opus) with disk-backed streaming cache (`64 KB` I/O buffers) and non-blocking uncached seeking (`#EXTINF` HLS segment jumps, HTTP `206` Range offsets, and Ogg Opus page re-sync) so seeking uncached tracks never freezes the UI.
- **Liquid Glass UI & Dynamic Cover Backdrop:** Frameless floating rounded islands (`20px`/`22px` radii, inspired by `ytm-rs` and `LazerProOk1/soundcloud_mod`) over a pure-CPU animated 3-color k-means drifting cover backdrop, paired with specular rim highlights, animated navigation pill transitions, slide-up Now Playing sheet, Lucide vector icons, and Unicode NFC normalization for crisp Vietnamese and international typography.
- **Zero-Spin System Tray & Working-Set Trim:** Driven strictly by `ControlFlow::Wait`/`WaitUntil` with a dedicated headless background playback controller for auto-advance, global Windows Media Keys (SMTC), and tray controls. Minimizing to the tray parks the UI event loop completely, releases transient GPU artwork/backdrop/icon textures, and trims the Windows working set (`K32EmptyWorkingSet`).

---

## Interface Previews

### Immersive Now Playing

Animated slide-up Liquid Glass stage over a moving 3-color cover-extracted backdrop with shadowed artwork, stream quality badge, and an integrated Up Next queue panel.

<p align="center">
  <img src="docs/preview-nowplaying.png" alt="MotlySCL Now Playing" width="100%" />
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
| **Audio Engine** | Streaming disk cache (`64 KB` I/O buffers), SoundCloud Go+ 256kbps AAC / 160kbps AAC / MP3 / pure-Rust Ogg Opus, non-blocking async uncached seek (`#EXTINF` HLS segment / HTTP Range / Ogg page re-sync), bounded 28-entry LRU artwork cache, panic-safe demuxer isolation, automatic audio device recovery |
| **DSP & Controls** | 10-band graphic equalizer (`31 Hz`–`16 kHz`) with Auto-Headroom anti-clip and 8 presets, live `cpal` output device switcher, playback speed (`0.50x`–`2.00x`), Shuffle, Repeat Off/All/One |
| **Library & Search** | Direct SoundCloud Track Search with pagination, Liked Tracks with instant filter and Like/Unlike sync, Playlists grid and detail view with batch track hydration, editable playback Queue |
| **Appearance** | Liquid Glass floating islands (`20px`/`22px` radii, specular rims, smooth transitions), animated 3-color drifting cover backdrop (`Live Backdrop`), Static Cover Blur, Ambient Glow, Solid Dark, brightness slider, Dynamic cover-extracted or fixed accent colors, Compact/Cozy row density, frameless titlebar |
| **Windows Integration** | Zero-spin System Tray (`ControlFlow::Wait`, GPU texture release & working-set trim on hide) with minimize-on-close, global hardware Media Keys & Windows SMTC overlay, custom embedded `.exe` icon, portable `config.json` mode, automatic `crash.log` diagnostics |

---

## Quick Start

1. Download `motly-scl.exe` from the [Latest Release](https://github.com/motly-suana/MotlySCL/releases/latest) (single portable Windows x64 executable, no installer required).
2. Run `motly-scl.exe`. You can search and play public tracks immediately, or sign in to access your Liked Tracks, Playlists, and SoundCloud Go+ HQ streams.

### Signing In with `oauth_token`

MotlySCL authenticates directly with SoundCloud without embedding a browser:

1. Open [soundcloud.com](https://soundcloud.com) in your browser and log in to your account.
2. Press `F12` to open Developer Tools.
3. Go to **Application** (Chrome/Edge) or **Storage** (Firefox) -> **Cookies** -> `https://soundcloud.com`.
4. Copy the value of the `oauth_token` cookie (format `2-xxxxxx-xxxxxxxx-xxxxxxxxxxxxxx`).
5. In MotlySCL, open **Settings -> Account & General**, paste the token, and click **Sign In**.

Your token is saved locally in `%APPDATA%\MotlySCL\MotlySCL\config\config.json` (or beside `motly-scl.exe` if you create an empty `config.json` next to the binary for portable mode).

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
