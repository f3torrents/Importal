# Contributing to Importal

Thanks for considering a contribution. Importal is a small Linux desktop
project; focused bug reports and well-tested pull requests are the most useful
contributions.

## Before you start

- Search existing issues and pull requests.
- For a substantial feature or behavior change, open an issue first so the
  scope can be agreed.
- Report vulnerabilities privately as described in [SECURITY.md](SECURITY.md).

## Development setup

Importal needs a Rust toolchain (the repository pins `stable`) plus GTK 4,
libadwaita, and GExiv2 development packages.

Fedora:

```bash
sudo dnf install gtk4-devel libadwaita-devel libgexiv2-devel exiv2-devel ffmpeg
```

Debian / Ubuntu:

```bash
sudo apt install libgtk-4-dev libadwaita-1-dev libgexiv2-dev libexiv2-dev ffmpeg
```

AppImage work additionally needs `patchelf` and `curl`.

## Checks

Run the same checks as CI before opening a pull request:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo build --workspace --release --all-features
```

For UI changes, run the app and describe the before/after behavior in the pull
request. Screenshots should be cropped and must not contain personal photos,
private filenames or full filesystem paths.

## Code layout

```text
crates/core/   import-core: UI-independent scanning and data logic
crates/cli/    import-cli:  the `importal` CLI binary
crates/gui/    import-gui:  the `importal-gui` GTK4 desktop binary
docs/          architecture, naming, importing and GUI notes
packaging/     desktop files, icons, AppImage and local installer
```

Keep the core library free of GTK dependencies. Shared naming, scanning,
copying, state and thumbnail logic belongs in `import-core`.

## Commits and pull requests

- Keep commits focused and explain the reason for the change.
- Update documentation when behavior changes.
- Add or update tests for core logic where practical.
- Do not commit `target/`, `.build/`, generated AppImages, tools, personal
  media or configuration files.

## License

By contributing, you agree that your contribution is licensed under
GPL-3.0-or-later, the same license as the project. No separate CLA is required.
