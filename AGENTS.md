# Agent Instructions

## Package Manager & Build
Use **Cargo** inside `desktop/`:
- Test: `cargo test --manifest-path desktop/Cargo.toml`
- File-scoped test: `cargo test --manifest-path desktop/Cargo.toml <test_name>`
- Windows clippy: `cargo clippy --manifest-path desktop/Cargo.toml --target x86_64-pc-windows-gnu --all-targets -- -D warnings`
- Release `.exe`: `cargo build --manifest-path desktop/Cargo.toml --release --target x86_64-pc-windows-gnu`

## Key Locations
- Desktop Rust source: `desktop/src/api/`, `desktop/src/audio/`, `desktop/src/ui/`, `desktop/src/config.rs`
- Docs & Legal: `README.md`, `README.vi.md`, `SECURITY.md`, `LICENSE`, `THIRD_PARTY_NOTICES.md`
- Companion gateway & website (`motlysuana.org`): `motly-suana/motly-auth-api`

## Mandatory Update Sync
For every feature update, release, or auth/network/storage change:
1. Update `README.md` and `README.vi.md` (features, benchmarks/binary size, roadmap status).
2. Review and update `SECURITY.md` and Privacy & Security sections to match exact outbound hosts and storage behavior.
3. Sync the live embedded website at `motly-suana/motly-auth-api` (`internal/web/index.html`, `internal/web/assets/*`) and run `go test -race ./...`.

## Commit Attribution
Author all commits strictly as `Motlysuana`. Never add AI `Co-Authored-By:` trailers.
