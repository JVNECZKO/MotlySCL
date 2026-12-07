# MotlySCL Project Workflow, Build Stability & Session Handoff

Canonical concise rules live in [AGENTS.md](AGENTS.md). Follow this runbook on every bug fix, optimization, build/CI change, and release.

---

## 1. Mandatory Development Workflow
1. **Root-Cause Investigation (Before Any Edit)**
   - Trace full data flow across `api/`, `platform/`, `audio/`, `artwork/`, `cast/`, `presence/`, and `ui/` using `codebase-memory` / `search_code`.
   - Separate real code bugs from OS-specific quirks (Windows/Linux/macOS) and UX discoverability gaps before editing.
2. **API & Crate Verification**
   - Verify exact pinned crate versions in `desktop/Cargo.toml` (`egui 0.33`, `glutin 0.32`, `winit 0.30`, `rodio 0.22.2`, `windows-sys 0.59`, `objc2-* 0.3.2`, `tokio 1`) via Context7 or crate source before touching FFI/GL/async code.
   - Prefer stdlib or already-locked crates (`ring`, `windows-sys`, `objc2`, `url`) over adding new crates.
3. **Implementation & Modularity**
   - Keep pure/reusable subsystems in standalone testable modules (`time_fmt.rs`, `library_cache.rs`, `history.rs`, `platform/font_mmap.rs`).
   - Preserve Liquid Glass UI aesthetics, bilingual localization (`English` + `Tiếng Việt` in `src/i18n.rs`), and all 14 modular performance toggles.
4. **Verification Gate (Required Before Commit/Push)**
   - Linux host:
     ```bash
     cd desktop
     cargo test --locked
     cargo clippy --locked --all-targets -- -D warnings
     cargo check --locked --features demo-capture
     ```
   - Windows cross-check:
     ```bash
     cd desktop
     cargo clippy --locked --target x86_64-pc-windows-gnu --all-targets -- -D warnings
     cargo check --locked --target x86_64-pc-windows-gnu
     ```
   - macOS CI / host:
     ```bash
     cd desktop
     cargo test --locked
     cargo clippy --locked --target aarch64-apple-darwin --all-targets -- -D warnings
     cargo clippy --locked --target x86_64-apple-darwin --all-targets -- -D warnings
     ```
   - Never claim tests pass without fresh command output. If the current container lacks `alsa-lib-devel`/`dbus-devel`/`mingw-w64`, explicitly report what was verified locally (`rustfmt`, `cargo metadata --locked`, standalone unit tests) and what requires host/CI verification.

---

## 2. Build, Packaging & Cross-Platform Stability Checklist (Never Regress)
| Area | Mandatory Invariant | Why It Breaks Builds / Users |
| :--- | :--- | :--- |
| **`Cargo.lock` & `--locked`** | Always run `cargo metadata --format-version 1 >/dev/null && cargo metadata --locked --format-version 1 >/dev/null` after changing `Cargo.toml` features/deps. | Every CI & Release workflow passes `--locked`; stale `Cargo.lock` fails immediately. |
| **Panic Strategy** | Keep `panic = "unwind"` in `[profile.release]` (`desktop/Cargo.toml`). | `decode.rs` uses `catch_unwind` to recover from malformed/streaming decoder panics instead of crashing the app. |
| **Cross-Platform `cfg` Gates** | Gate Unix (`PathBuf`, `OpenOptionsExt`, `PermissionsExt`), Win32 (`windows-sys`), and macOS (`objc2-*`) imports/helpers precisely. | CI runs `clippy --all-targets -- -D warnings` on Linux, Windows GNU, and macOS arm64/x64 — a single unused import on one OS breaks CI. |
| **Windows Build (`build.rs`)** | Preserve `rc.exe` (MSVC) and `x86_64-w64-mingw32-windres` (GNU) resource embedding + static `libgcc`/`lpthread` in `desktop/.cargo/config.toml`. | Missing icon resources or missing `libgcc_s_seh-1.dll` / `libwinpthread-1.dll` on clean Windows PCs. |
| **Linux AppImage (`appimage.yml`)** | Build inside `ubuntu:20.04` (`MAX_GLIBC <= 2.31`); bundle `libasound.so.2`, `libdbus-1.so.3`, `libxkbcommon*`, `libX*`, `libwayland-*`; keep `AppRun` host-ALSA preload + `main.rs::restore_appimage_preload_env()`. | Newer GLIBC breaks Ubuntu 20.04/Debian 11; missing dlopen libs crash `winit`/Wayland/X11; missing host-ALSA preload breaks PipeWire/Pulse plugins on Fedora/Arch. |
| **macOS Universal (`build-macos.sh`)** | Keep `MACOSX_DEPLOYMENT_TARGET=11.0`, pass `otool -arch all -L` (zero `/opt/homebrew`, `/usr/local`, `@rpath`, `/Library/Frameworks`), pass `codesign --verify --deep --strict`, keep `NSLocalNetworkUsageDescription` in `packaging/macos/Info.plist`. | Stray Homebrew dylibs crash on users' Macs; missing `NSLocalNetworkUsageDescription` breaks Cast/DLNA prompts on macOS 15 Sequoia+. |

---

## 3. Runtime, Memory & Concurrency Invariants (Never Regress)
- **Audio Mutex Lock Order (`desktop/src/audio/engine.rs`)**:
  - Strict global order: `self.active` -> `self.player` -> `self.fading_out` (or clone & drop `self.active` before locking `self.player`). Never acquire `self.player` before `self.active` (AB-BA deadlock between `trigger_crossfade` and `seek_async`/`reload_on_current_device`).
  - Re-check `transition_gen` and `load_gen.compare_exchange(...)` while holding locks in `trigger_crossfade` so cancelled transitions never orphan `fading_out` at full gain or abort a newer `play_track`.
  - Short-circuit `default_output_signature()` when a specific non-default device is selected; short-circuit flat EQ `headroom_db`; release WSOLA OLA buffers on EOF; sanitize non-finite samples in `transition.rs`.
- **Cancel-Safe Async Framing & Cast Reliability**:
  - Never poll multi-`read_exact` async functions inside `tokio::select!` (`cast/cast_proto.rs`, `presence/discord.rs`). Always use persistent `Vec<u8>` + `AsyncReadExt::read_buf` (`read_cast_frame_buffered`, `read_frame_buffered`).
  - Abort both `live` and `dl_handle` (and delete `.part`) when a Cast load is cancelled; clear `snap.loading_gen = 0` + `TrackBuffering { buffering: false }` on Cast/DLNA load errors.
  - Apply write timeout (`15s`) + `shutdown_rx` select on `cast/relay.rs` `write_all`; always stream from offset `0` on `200 OK` when `known_total.is_none()` (`Accept-Ranges: none`).
- **OpenGL, `egui_glow` & RAM Budget (`2–8 MB` Tray · `< 90 MB` Open)**:
  - Pick minimal GL config `(num_samples, depth_size, stencil_size)` in `desktop/src/platform/runner.rs` (avoids 15–35 MB driver MSAA/depth bloat).
  - Declare `painter` BEFORE `gl_state` in `ActiveRunner`; guard `on_exit()` + `painter.destroy()` with idempotent `shutdown_done`.
  - Apply `textures_delta.set` even in occluded non-GPU frames so un-occluding never loses artwork or font atlas updates.
  - Run one minimal empty `egui_ctx.run` pass in `flush_and_trim_working_set` so `reset_heavy_script_fonts` actually drops old `epaint::Fonts` before `trim_process_memory()`; call `ctx.clear_animations()` in `release_idle_ui_resources`.
  - Keep `egui` `default_fonts` disabled; load OS fonts via zero-copy read-only `desktop/src/platform/font_mmap.rs`; skip redundant Chinese `.ttc` when JP CJK is already loaded; keep Tokio compact (`worker_threads(1)`, `max_blocking_threads(2)`, `512 KB` stack).
- **macOS Background Playback**:
  - `desktop/src/platform/macos_app.rs::set_playback_activity` holds `NSActivityOptions::UserInitiated | NSActivityOptions::LatencyCritical` while playing/loading/fading/casting, and releases it after `MACOS_APP_NAP_GRACE_SECS` (5s) idle (including `snapshot == None`), on `stop()`, `disconnect_cast()`, and `on_exit()`.
  - `desktop/src/platform/runner.rs` handles `StartCause::ResumeTimeReached` while `st.occluded == true` by arming `st.next_repaint = Some(Instant::now())` for `about_to_wait` non-GPU `paint_frame` (macOS drops `window.request_redraw()` when occluded).
- **Windows Tray & Single Instance**:
  - `tray.rs` Windows restore uses `IsIconic` (`SW_RESTORE` only if minimized, else `SW_SHOW` so maximized windows stay maximized), lets `WakeFromTray` run `on_restore_from_tray()`, never flashes `SW_SHOW` on Quit, and uses `mark_minimized()` on taskbar minimize without calling `SW_HIDE`.
  - `single_instance.rs` closes `pipe_handle` if IPC thread spawn fails and backs off (`50ms`) on unexpected `ConnectNamedPipe` errors.
- **Persistence, Thumbnails & Security**:
  - Guest & signed-in history: `history.rs` uses `write_atomic_private`, records both UI plays and `HeadlessController` auto-advance, and surfaces on the empty Search landing view + Queue tab.
  - Credentials: Windows DPAPI (`dpapi:v1:`), macOS local ChaCha20-Poly1305 (`local:v1:` + `0600` `secrets.key`), Linux Secret Service (`secret-service:v1:`) with automatic `local:v1:` fallback. `library_cache.json` gives instant startup library restoration and is purged on `logout()` or account switch.
  - Artwork (`artwork/mod.rs`): CDN fallback (`-t200x200.` -> `-large.` -> `-t300x300.` -> `-t500x500.`), `hero_gen` stale guard, `8 MiB` byte cap, 60s cooldown retry, and `artist_avatar_url` fallback.
  - Security: Validate `https://` on OAuth `login.url` before `webbrowser::open`; copy Firefox `cookies.sqlite` via `std::io::copy` into a `0o600` FD (never `fs::copy` which clobbers `0o600`).

---

## 4. Git, Release & Website Sync Protocol
- Commit as `Motlysuana <saoluutatca1@gmail.com>` (`feat(...)`, `fix(...)`, `perf(...)`, `docs(...)`); **never** append AI `Co-Authored-By:`.
- On any release or auth/storage/network change:
  1. Sync `README.md`, `README.vi.md`, `SECURITY.md`, `PRIVACY.md`, `TERMS.md`, `THIRD_PARTY_NOTICES.md`, and `desktop/org.motlysuana.MotlySCL.appdata.xml`.
  2. Wait for GitHub Release workflow to finish; populate exact sizes (`MiB`) and SHA-256 strictly from `SHA256SUMS.txt`.
  3. Update GitHub Release notes (`gh release edit`) with bilingual EN + VI notes and full Downloads & Checksums table.
  4. Sync `motlysuana.org` (`internal/web/*`, `web_test.go`, docs) and run `go test -race -count=1 ./...` + `go vet ./...`.
