# Candlewick

A Rust/GPUI app for the macOS menu bar and the Windows taskbar. Read `README.md` and the relevant pages in `docs/`. Use `docs/workspace.md` (windows, routing, keys), `docs/design.md` (palette, visual language), `docs/studio.md` (offscreen tests), `docs/hours.md` (calendars), `docs/holdings.md`, `docs/alerts.md`, `docs/i18n.md`, `docs/market-data-providers.md`, `docs/agent-access.md`, `docs/windows.md`, `docs/macos-tray.md`, `docs/release.md`.

## Checks

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace          # includes the prism renderer
```

- On macOS or Windows use `CANDLEWICK_RENDER_DIR=<dir> cargo test --locked --features test-support --test macos_bar --test asset_ui --test studio` for PNG captures. Look at light and dark in en, zh-CN and ja. Use `CANDLEWICK_STUDIO=list` with `--test studio` for individual scenes. Only the explicitly requested `public`, `public-venues` and `settlement` scenes access public feeds. Use `play` for a scripted sequence or `CANDLEWICK_INSPECT=1` for measurements alongside each PNG. On Windows, the legacy macos_bar test exercises the shared component gallery. Run `cargo test --locked --features test-support --lib taskbar_frames` for the Direct2D taskbar bitmap checks.
- Check Windows from macOS with `XWIN_ACCEPT_LICENSE=1 cargo xwin clippy --locked --target x86_64-pc-windows-msvc --all-targets -- -D warnings` (needs `rustup target add x86_64-pc-windows-msvc` and `cargo install cargo-xwin`). This checks Windows paths without running the application.
- `i18n::tests::app_messages_are_used` fails on unused messages. Remove the keys in all three languages.
