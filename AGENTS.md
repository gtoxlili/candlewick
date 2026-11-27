# Candlewick

A Rust/GPUI app for the macOS menu bar and the Windows taskbar. Read `README.md` and the `docs/` page for the area you change: `docs/workspace.md` (windows, routing, keys), `docs/design.md` (palette, visual language), `docs/holdings.md`, `docs/alerts.md`, `docs/i18n.md`, `docs/market-data-providers.md`, `docs/agent-access.md`, `docs/windows.md`, `docs/macos-tray.md`, `docs/release.md`.

## Checks

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked          # on macOS this also runs tests/macos_bar.rs and tests/asset_ui.rs
```

- Offscreen renders: `CANDLEWICK_RENDER_DIR=<dir> cargo test --test macos_bar --test asset_ui` writes every sample window as PNG. Look at them for UI changes, light and dark, en / zh-CN / ja.
- Windows from macOS: `XWIN_ACCEPT_LICENSE=1 cargo xwin clippy --locked --target x86_64-pc-windows-msvc --all-targets -- -D warnings` (needs `rustup target add x86_64-pc-windows-msvc` and `cargo install cargo-xwin`). It type-checks `src/platform/windows` and every `cfg(windows)` path; it does not run anything.
- `i18n::tests::app_messages_are_used` fails on a locale key no code says; remove such keys from all three languages.
