# Releasing Importal

## One-time GitHub setup

1. Create the `f3torrents/importal` repository (or update the URLs in this
   repository if the final name differs).
2. Set the repository description and topics, for example:
   - Description: `Linux photo and video importer for removable media`
   - Topics: `rust`, `gtk4`, `libadwaita`, `linux`, `photography`, `appimage`
3. Enable **Issues**, **Actions**, and **Private vulnerability reporting**
   under the repository settings. `SECURITY.md` and the issue template links
   expect private reporting to be available.
4. Push the `main` branch.

## Versioning

Versions use three numbers with a single-digit patch component:
`0.2.0` … `0.2.9`, then `0.3.0` (never `0.2.10`). Update:

- `Cargo.toml` `[workspace.package].version`
- `packaging/rust/build-appimage.sh` fallback default
- `README.md` and `packaging/rust/README.md` where the release filename is
  mentioned
- `CHANGELOG.md`

Run the full checks before tagging:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo build --workspace --release --all-features
```

## Publish a release

Commit the version bump, then create and push a matching tag:

```bash
git tag v0.2.1
git push origin main
git push origin v0.2.1
```

The `Release` workflow builds the AppImage, writes a `.sha256` file and creates
the GitHub release. The tag must match the Cargo version; the workflow enforces
this.

After the workflow finishes:

1. Download the AppImage and checksum from the release.
2. Verify the checksum and launch the AppImage on a clean user account.
3. Test at least one scan/import workflow with a non-personal test card image.
4. Check the release notes rendered from `CHANGELOG.md`/GitHub-generated notes.

## Later

- Consider signed AppImage releases and update metadata.
- Keep `cargo` dependencies and GitHub Actions versions reviewed.
