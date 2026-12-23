# Contributing to DeskForge

Thank you for contributing to DeskForge.

## Local Setup

### Prerequisites
- Windows 10/11 (x64)
- Rust stable toolchain (`rustup` with Edition 2024 support)
- WebView2 Runtime (pre-installed on Windows 11)

### Build & Verify

Run all quality gates locally before opening a pull request:

```powershell
cargo test --locked
cargo clippy --all-targets -- -D warnings
cargo audit --file Cargo.lock
```

## Widget Development

DeskForge uses a standardized HTML/CSS/JS Widget SDK with automatic wallpaper theme tokens (`/sdk/base.css`).
Read [WIDGET_SDK.md](WIDGET_SDK.md) to build and package `.dfwidget` widgets.

## Pull Request Rules

1. Keep pull requests focused on one feature, fix, or refactor.
2. Add unit tests for every bug fix, parser change, or security boundary.
3. Follow the security boundaries documented in [SECURITY.md](SECURITY.md). Never add unverified binary downloads or shell execution by default for imported widgets.
4. Ensure `cargo test --locked`, `cargo clippy --all-targets -- -D warnings`, and `cargo audit` pass without errors.
5. Never commit secrets, personal paths, or `widgets/*/data.json` files.

## License & Trademark

All contributions are licensed under the GNU General Public License v3.0 ([LICENSE](LICENSE)).
Review [TRADEMARK.md](TRADEMARK.md) before redistributing modified builds.
