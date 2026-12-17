#!/usr/bin/env bash
# Build the optional settings helper without changing the host checkout.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(git -C "$here" rev-parse --show-toplevel)
out=${1:-"$root/target/plugins"}
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
mkdir "$temp/source"
# Package against the working source tree, including local API changes.
# Only the built helper, manifest, launcher and license enter the ZIP.
(
    cd "$root"
    git ls-files -z --cached --others --exclude-standard |
        while IFS= read -r -d '' file; do
            if [[ -f "$file" || -L "$file" ]]; then printf '%s\0' "$file"; fi
        done | tar --null --no-recursion -T - -cf -
) | tar -x -C "$temp/source"
install -Dm644 "$here/rtx_settings.rs" "$temp/source/linux/app-core/examples/rtx_settings.rs"
install -m644 "$here/settings.ps1" "$temp/source/linux/app-core/examples/"
(
    cd "$temp/source"
    export CARGO_TARGET_DIR="${RTX_FRAME_GENERATION_TARGET_DIR:-$root/target/rtx-frame-generation-build}"
    cargo build --locked --release -p guesthouse-app-core --example rtx_settings
    install -Dm755 "$CARGO_TARGET_DIR/release/examples/rtx_settings" "$temp/rtx-frame-generation/bin/rtx_settings"
)
install -m755 "$here/bin/host" "$temp/rtx-frame-generation/bin/"
install -m644 "$here/plugin.toml" "$here/LICENSE" "$temp/rtx-frame-generation/"
mkdir -p "$out"
if [[ -e "$out/rtx-frame-generation" ]]; then echo "Choose a fresh output folder." >&2; exit 1; fi
mv -T "$temp/rtx-frame-generation" "$out/rtx-frame-generation"
