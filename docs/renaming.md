# Renaming Importal

The project keeps the product name separate from crate names. The crates remain
`import-core` and `import-cli`; only product-facing values need to change.

## Source of truth

[`crates/core/src/branding.rs`](../crates/core/src/branding.rs) contains:

- `PRODUCT_NAME` — human-readable name
- `SLUG` — lowercase identifier for config directories and packaging
- `APP_ID` — reverse-DNS Wayland/desktop identity
- `BINARY_NAME` — installed executable name

Everything user-facing in the core and CLI reads these constants or uses the
binary name from Cargo.

## Manual rename

1. Edit the constants in `crates/core/src/branding.rs`.
2. Edit the `[[bin]] name` entries in the CLI and GUI `Cargo.toml` files.
3. Rename `packaging/<app-id>.desktop.in` and update its `Name=`, `Exec=`,
   `Icon=` and `StartupWMClass=` values.
4. Update this README and any screenshots or docs that mention the old name.
5. Optionally change the app id to your own reverse-DNS namespace.

No crate names, Rust module names, or directory names are product-specific.

## Automated rename

```bash
./scripts/rename-product.sh "Cardferry" cardferry io.github.you.Cardferry
```

The script updates the branding constants, the CLI binary name, and the
desktop template. It does not rewrite prose in the README.

## Why the app id matters

On Wayland, KDE/GNOME group windows by the application id. Install the desktop
file as `<APP_ID>.desktop` and make sure the running process reports the same
id. On X11, `StartupWMClass` must match the window class instead.
