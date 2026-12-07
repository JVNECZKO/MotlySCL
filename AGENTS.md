# MotlySCL Agent Instructions

Pure native Rust SoundCloud desktop client (`desktop/`, edition 2021, `winit` + `glutin` + `egui_glow` + `rodio` + `rustls`). Detailed runbook: [HANDOFF.md](HANDOFF.md).

## Toolchain & Commands
Run inside `desktop/` (Linux needs `libasound2-dev`, `libdbus-1-dev`, `pkg-config`, `mingw-w64`):

| Task | Command |
| :--- | :--- |
| Unit tests (locked) | `cargo test --locked` |
| Single test filter | `cargo test --locked <test_name>` |
| Linux Clippy gate | `cargo clippy --locked --all-targets -- -D warnings` |
| Demo-capture check | `cargo check --locked --features demo-capture` |
| Windows cross-check | `cargo clippy --locked --target x86_64-pc-windows-gnu --all-targets -- -D warnings` |
| Sync `Cargo.lock` | `cargo metadata --format-version 1 >/dev/null && cargo metadata --locked --format-version 1 >/dev/null` |
| macOS Universal build | `./scripts/build-macos.sh --universal --dmg` (repo root on macOS) |

## Commit & Contributor Policy
- Author identity: `Motlysuana <saoluutatca1@gmail.com>`. **NEVER** add AI `Co-Authored-By:` trailers.
- Before merging community PRs, verify author UID matches `<real_uid>+<login>@users.noreply.github.com`; warn the user if mismatched.

## Build & Packaging Stability (Mandatory — Never Break)
- **Locked Builds & Panic Strategy**: Keep `panic = "unwind"` in `desktop/Cargo.toml` (`catch_unwind` recovers from decoder panics). Always sync `desktop/Cargo.lock` after any `Cargo.toml` edit (all CI/release builds pass `--locked`).
- **Cross-Platform `cfg` Hygiene**: Every OS-only import (`PathBuf`, `OpenOptionsExt`, `PermissionsExt`, Win32/ObjC) MUST be `#[cfg(...)]`-gated cleanly across Windows, Linux, and macOS (`-D warnings` fails CI).
- **Linux AppImage** (`.github/workflows/appimage.yml`): Build inside `ubuntu:20.04` (`MAX_GLIBC <= 2.31`); bundle `libasound.so.2`, `libdbus-1.so.3`, `libxkbcommon*`, `libX*`, `libwayland-*`; keep `AppRun` host-ALSA preload + `main.rs::restore_appimage_preload_env()`.
- **macOS Universal** (`scripts/build-macos.sh`, `packaging/macos/Info.plist`): Keep `MACOSX_DEPLOYMENT_TARGET=11.0`, zero non-system linkage (`otool -arch all -L`), ad-hoc `codesign --verify --deep --strict`, and `NSLocalNetworkUsageDescription` (macOS Sequoia+ Cast/DLNA). Never use macOS login Keychain (triggers unsigned prompt storms).
- **Windows** (`desktop/build.rs`, `desktop/.cargo/config.toml`): Keep `rc.exe` (MSVC) / `windres` (GNU) icon embedding and static `libgcc`/`lpthread` flags.

## Runtime, Concurrency & RAM Guardrails (Mandatory)
- **Modular Single Responsibility**: Independent subsystems live in dedicated modules (`time_fmt.rs`, `library_cache.rs`, `platform/font_mmap.rs`); never bloat `main.rs` or `ui/mod.rs`.
- **Audio Lock Order & Transitions** (`desktop/src/audio/engine.rs`): Strict lock order `active` -> `player` -> `fading_out` (never `player` before `active` — prevents AB-BA deadlock). Re-validate `transition_gen` and `compare_exchange` `load_gen` under locks in `trigger_crossfade`.
- **Cancel-Safe `tokio::select!` Framing**: Never poll multi-`read_exact` readers inside `select!` (`cast/cast_proto.rs`, `presence/discord.rs`); always use `read_buf`-backed buffered readers. Apply write timeouts + shutdown select on LAN relay (`cast/relay.rs`).
- **Zero-Spin Event Loop, GL & macOS Background Playback** (`platform/runner.rs`, `platform/macos_app.rs`):
  - Never use `ControlFlow::Poll`. Pick minimal GL config (`num_samples=0, depth=0, stencil=0`).
  - Declare `painter` BEFORE `gl_state` in `ActiveRunner`; call `on_exit()` + `painter.destroy()` via idempotent `shutdown_once`.
  - Apply `textures_delta.set` even on occluded frames; run one minimal empty `egui_ctx.run` pass in `flush_and_trim_working_set` so `reset_heavy_script_fonts` actually drops old `epaint::Fonts`; call `ctx.clear_animations()` on idle.
  - While `st.occluded == true`, handle `ResumeTimeReached` by arming `about_to_wait` non-GPU `paint_frame` (macOS drops `request_redraw()`). Hold `NSProcessInfo` `UserInitiated | LatencyCritical` (`macos_app::set_playback_activity`) while playing/loading/casting and release on idle/stop/disconnect/exit.
- **Low-RAM Fonts & Thumbnails**: Keep `egui` `default_fonts` disabled; load OS fonts via read-only `font_mmap::load_system_font_bytes`; skip redundant Chinese `.ttc` when JP CJK is loaded. Keep artwork CDN fallback (`-t200x200.` -> `-large.` -> `-t300x300.` -> `-t500x500.`), `hero_gen` stale guard, `8 MiB` cap, cooldown retry, and `artist_avatar_url` fallback.
- **Persistence & Security**: Never write plaintext `oauth_token`/`oauth_session_id` to `config.json` (DPAPI on Windows, `local:v1:` ChaCha20-Poly1305 on macOS, Secret Service + `local:v1:` fallback on Linux). Use `write_atomic_private` for config/history/library cache; validate `https://` on OAuth browser URLs; preserve `0o600` when copying Firefox cookie DBs.

## Standard Workflow
1. **Debug First**: Trace root cause in code before editing; never guess or patch symptoms.
2. **Test-Driven**: Add/update unit tests for every bug fix, parser, cache, or persistence rule.
3. **Verify**: Run `cargo test --locked` and `cargo clippy --locked --all-targets -- -D warnings` (Linux + Windows + macOS CI) before claiming done.
4. **Release & Docs Sync**: Sync `README.md`, `README.vi.md`, `SECURITY.md`, `PRIVACY.md`, `TERMS.md`, `THIRD_PARTY_NOTICES.md`, `desktop/org.motlysuana.MotlySCL.appdata.xml`, bilingual GitHub Release notes, and `motlysuana.org` — fill sizes & SHA-256 **only** from `SHA256SUMS.txt` after the Release workflow finishes.
