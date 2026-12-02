<div align="center">

**English** · [Tiếng Việt](./README.vi.md)

<br />

# 🎧 MotlySCL

### Ultra-Lightweight Pure Native Rust SoundCloud Client for Windows

*Zero Electron · Zero WebView2 · Direct `api-v2.soundcloud.com` · Go+ HQ (256kbps AAC)*

<br />

[![Rust](https://img.shields.io/badge/Rust-Pure%20Native-dea584?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Release](https://img.shields.io/github/v/release/motly-suana/MotlySCL?style=for-the-badge&color=FF5500)](https://github.com/motly-suana/MotlySCL/releases/latest)
[![UI](https://img.shields.io/badge/UI-eframe%20%2F%20egui%200.33-FF5500?style=for-the-badge)](https://github.com/emilk/egui)
[![Audio](https://img.shields.io/badge/Audio-rodio%200.22%20%2B%20Go%2B%20256k-1DB954?style=for-the-badge)](https://github.com/RustAudio/rodio)
[![Platform](https://img.shields.io/badge/Platform-Windows%20x64-0078D6?style=for-the-badge&logo=windows&logoColor=white)](#download)
[![Binary](https://img.shields.io/badge/Executable-7.7%20MB%20Static-181818?style=for-the-badge)](#architecture--memory-budget)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow?style=for-the-badge)](./LICENSE)

</div>

---

## ✨ Why MotlySCL?

Modern desktop music clients bundled with Electron or WebView2 routinely consume **300–450 MB of RAM** just to render a browser shell. **MotlySCL** drops the entire browser runtime and replaces it with a compiled, pure-Rust desktop engine built on **`eframe` / `egui` (`glow`)** and **`rodio`**.

- ⚡ **Pure Native Rust (`7.7 MB` `.exe`):** Single static Windows binary with zero Electron, zero WebView2, zero OpenSSL, and zero external `.dll` dependencies.
- 🪶 **Ultra-Low Memory Architecture (~50 MB target RAM):** Engineered around streaming 64 KB buffers, bounded artwork caching (~3.4 MB max), reactive repainting, and automatic Windows working-set trimming when minimized to the System Tray.
- 🎵 **SoundCloud Go+ HQ Streaming:** Supports up to **256kbps AAC (`aac_256k`)** alongside `aac_160k`, `mp3_1_0`, and pure-Rust **Opus (`opus_0_0`)** over both progressive streams and HLS fMP4 (`#EXT-X-MAP`), wrapped in `PanicSafeSource` + `panic = "unwind"` for rock-solid playback stability.
- 🔒 **100% Open Source & Direct API:** Talks directly to `https://api-v2.soundcloud.com` from your machine with your own `oauth_token` and auto-scraped `client_id` — **no intermediary proxy servers**, no telemetry, and no account credentials sent anywhere else.
- 🎨 **Liquid Glass + `ytm-rs`-Inspired Native UI:** Dynamic ambient artwork glow backdrop, floating translucent glass panels & bottom player dock with soft shadows, **100% custom crisp vector icons** (zero ugly emoji glyphs), native `Segoe UI` Regular/Semibold/Bold typography, Playlist cover-art grid cards with rising Play FABs, Hero headers, Now Playing focus view, Shuffle & Repeat, and floating glass toasts.
- 🪟 **Windows Integration:** System Tray icon (minimize-to-tray on close, quick playback controls) and hardware **Media Keys** via Windows SMTC (`souvlaki`).

---

## 🚀 Features

| Category | Details |
| :--- | :--- |
| **Catalog & Playback** | Global pill **Search** (works even without logging in), **Likes** Hero view, **Playlists** cover-art card grid + sidebar quick list, **Queue**, **Now Playing** focus view, **Shuffle** & **Repeat** (`Off` / `All` / `One`) |
| **Streaming Audio Engine** | Instant playback after **128 KB** downloaded via `GrowingReader`, continuous streaming with **64 KB** buffered I/O, hover time-preview seek bar, volume control, auto-reconnect on device changes, and `PanicSafeSource` decoder isolation |
| **Disk Audio Cache** | Bounded **250 MB** LRU disk cache with `.q` quality sidecars (automatically re-upgrades cached tracks when Go+ HQ becomes available) |
| **Cover Art & Ambient Glow** | Asynchronous fetcher (`4` concurrent downloads max) resized to `128×128 RGBA` in a strict **48-entry LRU** cache (~3 MB) + dominant color extraction for smooth ambient lighting (+ 1 active `320×320` hero cover for Now Playing) |
| **Windows Controls** | System Tray menu (`Show / Hide`, `Play / Pause`, `Next Track`, `Previous Track`, `Quit`) + Windows SMTC hardware Media Keys |
| **Keyboard Shortcuts** | `Space` (Play / Pause) · `Ctrl + Right` (Next Track) · `Ctrl + Left` (Previous Track) *(active when text inputs are unfocused)* |
| **Portable Mode** | Automatically uses `config.json` & `cache\audio` next to `motly-scl.exe` if present; otherwise stores under `%APPDATA%` / `%LOCALAPPDATA%` |

---

## ⬇️ Download

Pre-built standalone binaries for **Windows x64** (`motly-scl.exe` and `SHA256SUMS.txt`) are published on [GitHub Releases](https://github.com/motly-suana/MotlySCL/releases/latest) — download and run directly, no installer or WebView2 runtime required.

---

## 🔑 Getting Your `oauth_token` (F12 Guide)

MotlySCL requires no embedded browser window to sign in. Anonymous **Search** works out of the box, while pasting your `oauth_token` in the sidebar unlocks **Likes**, **Playlists**, and **Go+ 256kbps AAC** streaming:

1. Open [soundcloud.com](https://soundcloud.com) in your browser and sign in to your account.
2. Press **`F12`** (or `Ctrl + Shift + I`) to open **Developer Tools**, then go to the **Network** tab *(or **Application** → **Cookies**)*.
3. Trigger any action (or reload), click a request to `api-v2.soundcloud.com`, and check **Request Headers** for:
   ```http
   Authorization: OAuth 2-298422-...
   ```
   *(Alternatively, copy the value of the `oauth_token` cookie under `https://soundcloud.com`.)*
4. Copy the token value (without the `OAuth ` prefix), click **Sign In** in MotlySCL (top-right or bottom-left), and paste it into the **`oauth_token`** input field.

### Configuration & Cache Paths

- **Standard Windows install:**
  - Config: `%APPDATA%\MotlySCL\MotlySCL\config.json`
  - Audio Cache: `%LOCALAPPDATA%\MotlySCL\MotlySCL\cache\audio`
- **Portable mode:** Create an empty `config.json` in the same folder as `motly-scl.exe` to keep configuration and `cache\audio` self-contained beside the executable.

---

## 🏗️ Architecture & Memory Budget

All crates in the dependency tree are pure Rust (`reqwest` with `rustls-tls`, pure-Rust `opus-decoder`, `rodio` with `symphonia`), allowing clean static cross-compilation without C TLS or WebView bindings.

```text
desktop/
├── Cargo.toml                  # Crate & release profile (opt-level="s", lto=true, panic="unwind")
├── .cargo/config.toml          # Windows GNU cross-compiler linker settings
└── src/
    ├── main.rs                 # Entry point, crash.log panic hook, Tokio runtime (2 workers)
    ├── config.rs               # AppConfig & portable/AppData JSON persistence
    ├── models.rs               # Track, Playlist, Queue, RepeatMode, Toast, and Stream models
    ├── api/
    │   ├── auth.rs             # Direct client_id scraper & /me Go+ account verification
    │   ├── catalog.rs          # Search, track likes (GET/PUT/DELETE), playlists & batch tracks
    │   └── stream.rs           # Go+ HQ (aac_256k -> aac_160k -> mp3_1_0 -> opus_0_0) & HLS
    ├── audio/
    │   ├── cache.rs            # GrowingReader, 128 KB start threshold, 250 MB LRU disk cache
    │   ├── decode.rs           # 64 KB BufReader + PanicSafeSource (MP3/AAC/Vorbis/pure-Rust Opus)
    │   ├── engine.rs           # Playback controller, seek, volume, auto device reconnect
    │   └── media_keys.rs       # Windows SMTC hardware Media Keys via souvlaki + COM init
    ├── artwork/mod.rs          # Async cover fetcher + 48-entry LRU + dominant color extractor
    ├── platform/tray.rs        # Windows System Tray & SetProcessWorkingSetSize trimming
    └── ui/                     # Liquid Glass + ytm-rs UI (theme, icons, widgets, views, modal)
```

### Memory Optimization Breakdown

| Component | Design Choice | Memory Impact |
| :--- | :--- | :--- |
| **UI Shell** | `eframe` / `egui` (`glow`) instead of Electron / WebView2 | Eliminates ~200–350 MB Chromium overhead |
| **Audio Playback** | 64 KB `BufReader` / `BufWriter` + bounded 2-segment HLS window | No full-track PCM decoding in RAM |
| **Cover Artwork** | Downscaled `128×128 RGBA` capped at `48` LRU entries (+ 1 active hero) | Capped at ~3.4 MB total texture memory |
| **Event Loop** | Reactive UI (animates while playing & visible; `0 Hz` paused/hidden) | Near-zero idle CPU & GPU wakeups |
| **System Tray** | Close button minimizes to tray + Win32 `SetProcessWorkingSetSize` | Trims resident RAM aggressively in background |

---

## 🛠️ Build from Source

### Cross-Compile Windows `.exe` from Linux

Install the MinGW-w64 toolchain and Rust Windows GNU target:

```bash
# Ubuntu / Debian / Codespaces
sudo apt-get update && sudo apt-get install -y mingw-w64
rustup target add x86_64-pc-windows-gnu

# Check, test, lint, and build the standalone 7.7 MB release binary
cd desktop
cargo check --target x86_64-pc-windows-gnu
cargo test
cargo clippy --target x86_64-pc-windows-gnu --all-targets -- -D warnings
cargo build --release --target x86_64-pc-windows-gnu
```

Output binary: `desktop/target/x86_64-pc-windows-gnu/release/motly-scl.exe`

### Native Build on Windows

```powershell
cd desktop
cargo build --release
```

Output binary: `desktop\target\release\motly-scl.exe`

---

## 📄 License & Attribution

This project is open source and licensed under the [MIT License](./LICENSE).

Core API & auth logic adapted from LazerProOk1/soundcloud_mod (MIT License).
