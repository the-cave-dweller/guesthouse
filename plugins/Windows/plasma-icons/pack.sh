#!/usr/bin/env bash
# Build the session bridge against a clean Guesthouse checkout.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(git -C "$here" rev-parse --show-toplevel)
out=${1:-"$root/target/plugins"}
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
mkdir "$temp/source"
bash "$root/plugins/api1/extract-sdk.sh" "$temp/source"
mkdir -p "$temp/source/linux/app-core/examples"
cp "$here"/{plasma_icons.rs,bridge.ps1,icons.ps1} "$temp/source/linux/app-core/examples/"
(
    cd "$temp/source"
    export CARGO_TARGET_DIR="${PLASMA_ICONS_TARGET_DIR:-$root/target/plasma-icons-build}"
    export CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_PROFILE_RELEASE_STRIP=symbols
    cargo build --locked --release -p guesthouse-app-core --example plasma_icons
    install -Dm755 "$CARGO_TARGET_DIR/release/examples/plasma_icons" "$temp/plasma-icons/bin/plasma_icons"
)
install -m755 "$here/bin/host" "$temp/plasma-icons/bin/"
install -m644 "$here/bin/theme.py" "$temp/plasma-icons/bin/"
install -m644 "$here/plugin.toml" "$here/LICENSE" "$temp/plasma-icons/"
mkdir -p "$out"
if [[ -e "$out/plasma-icons" ]]; then echo "Choose a fresh output folder." >&2; exit 1; fi
mv -T "$temp/plasma-icons" "$out/plasma-icons"
