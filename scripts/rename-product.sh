#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Rename the product without renaming the Rust crates.
#
# Usage:
#   ./scripts/rename-product.sh "New Name" newslug io.github.you.NewName

set -euo pipefail

if (( $# != 3 )); then
    printf 'Usage: %s "Product Name" slug reverse.dns.AppId\n' "$0" >&2
    exit 2
fi

NEW_NAME=$1
NEW_SLUG=$2
NEW_APP_ID=$3

python3 - "$NEW_NAME" "$NEW_SLUG" "$NEW_APP_ID" <<'PY'
import pathlib
import re
import sys

new_name, new_slug, new_app_id = sys.argv[1:4]
if not re.fullmatch(r"[a-z][a-z0-9-]*", new_slug):
    raise SystemExit(
        "slug must start with a lowercase letter and contain only "
        "lowercase letters, digits and hyphens"
    )
if not new_app_id:
    raise SystemExit("app id must not be empty")

# The script is run from the project root.
root = pathlib.Path.cwd()
if not (root / "crates/core/src/branding.rs").is_file():
    raise SystemExit("run this script from the project root")

branding = root / "crates/core/src/branding.rs"
text = branding.read_text()
old_slug = re.search(r'pub const SLUG: &str = "([^"]*)";', text).group(1)
old_name = re.search(r'pub const PRODUCT_NAME: &str = "([^"]*)";', text).group(1)
old_app_id = re.search(r'pub const APP_ID: &str = "([^"]*)";', text).group(1)
for key, value in (
    ("PRODUCT_NAME", new_name),
    ("SLUG", new_slug),
    ("APP_ID", new_app_id),
    ("BINARY_NAME", new_slug),
):
    text, count = re.subn(
        rf'pub const {key}: &str = "[^"]*";',
        f'pub const {key}: &str = "{value}";',
        text,
    )
    if count != 1:
        raise SystemExit(f"could not update branding constant {key}")
branding.write_text(text)

for relative, suffix in (
    ("crates/cli/Cargo.toml", ""),
    ("crates/gui/Cargo.toml", "-gui"),
):
    cargo = root / relative
    if not cargo.is_file():
        continue
    text = cargo.read_text()
    text, count = re.subn(
        r'(\[\[bin\]\]\s*\nname = ")[^"]*(")',
        rf'\g<1>{new_slug}{suffix}\g<2>',
        text,
    )
    if count != 1:
        raise SystemExit(f"could not update binary name in {relative}")
    cargo.write_text(text)

packaging = root / "packaging"
old_desktop = next(
    (
        path
        for path in (
            packaging / f"{old_slug}.desktop.in",
            packaging / f"{old_app_id}.desktop.in",
        )
        if path.is_file()
    ),
    None,
)
new_desktop = packaging / f"{new_app_id}.desktop.in"
if old_desktop is not None:
    desktop_text = old_desktop.read_text()
    desktop_text = re.sub(r"^Name=.*$", f"Name={new_name}", desktop_text, flags=re.M)
    desktop_text = re.sub(
        r"^Exec=.*$", f"Exec={new_slug}-gui", desktop_text, flags=re.M
    )
    desktop_text = re.sub(r"^Icon=.*$", f"Icon={new_slug}", desktop_text, flags=re.M)
    desktop_text = re.sub(
        r"^StartupWMClass=.*$",
        f"StartupWMClass={new_slug}-gui",
        desktop_text,
        flags=re.M,
    )
    old_desktop.write_text(desktop_text)
    if old_desktop != new_desktop:
        old_desktop.rename(new_desktop)

print(f"Renamed {old_name} ({old_slug}) to {new_name} ({new_slug})")
print(f"App id: {new_app_id}")
print("Update prose in README/docs manually if desired.")
PY
